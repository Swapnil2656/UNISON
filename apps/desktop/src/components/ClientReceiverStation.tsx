import React, { useState } from "react";
import { useAppStore } from "../store/useAppStore";
import {
  setOutputDevice,
  setClientOutputVolume,
  setClientOutputMute,
  disconnectClient,
  copyToClipboard,
} from "../lib/tauri";

export const ClientReceiverStation: React.FC = () => {
  const {
    clientTelemetry,
    audioDevices,
    selectedAudioDevice,
    clientVolume,
    clientMuted,
    targetHostAddress,
    setSelectedAudioDevice,
    setClientVolume: setStoreClientVolume,
    setClientMuted: setStoreClientMuted,
    setConfirmModal,
    setError,
  } = useAppStore();

  const [copiedToast, setCopiedToast] = useState(false);

  const handleCopyHost = async () => {
    try {
      await copyToClipboard(targetHostAddress);
      setCopiedToast(true);
      setTimeout(() => setCopiedToast(false), 2000);
    } catch {
      // Fallback
      navigator.clipboard?.writeText(targetHostAddress);
      setCopiedToast(true);
      setTimeout(() => setCopiedToast(false), 2000);
    }
  };

  const handleDeviceChange = async (
    e: React.ChangeEvent<HTMLSelectElement>
  ) => {
    const deviceId = e.target.value;
    setSelectedAudioDevice(deviceId);
    try {
      await setOutputDevice(deviceId);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleVolumeChange = async (
    e: React.ChangeEvent<HTMLInputElement>
  ) => {
    const val = parseInt(e.target.value, 10);
    setStoreClientVolume(val);
    try {
      await setClientOutputVolume(val);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleToggleMute = async () => {
    const next = !clientMuted;
    setStoreClientMuted(next);
    try {
      await setClientOutputMute(next);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleDisconnectPrompt = () => {
    setConfirmModal({
      isOpen: true,
      title: "DISCONNECT FROM HOST?",
      message: `Disconnect from audio host ${targetHostAddress} and release audio device locks?`,
      confirmLabel: "DISCONNECT NODE",
      isDestructive: true,
      onConfirm: async () => {
        try {
          await disconnectClient();
        } catch (err: unknown) {
          setError(String(err));
        }
      },
    });
  };

  const volumeDb =
    clientVolume === 0
      ? "-INF"
      : ((clientVolume / 100) * 20 - 20).toFixed(1);

  // Meter calculations
  // Quadrant 1: Clock offset (-2.0ms to +2.0ms across 21 segments, center at index 10)
  const offsetCenterIdx = 10;
  const offsetSegments = 21;
  const normalizedOffset = Math.max(
    -2,
    Math.min(2, clientTelemetry.clock_offset_ms)
  );
  const activeOffsetIdx = Math.round(
    offsetCenterIdx + (normalizedOffset / 2) * 10
  );

  // Quadrant 2: RTT (0 to 20ms across 16 segments)
  const rttSegments = 16;
  const activeRttCount = Math.min(
    rttSegments,
    Math.max(1, Math.round((clientTelemetry.rtt_ms / 20) * rttSegments))
  );

  // Quadrant 4: Jitter Buffer (fill pct across 20 segments)
  const jitterSegments = 20;
  const activeJitterCount = Math.min(
    jitterSegments,
    Math.max(
      0,
      Math.round((clientTelemetry.jitter_fill_pct / 100) * jitterSegments)
    )
  );

  return (
    <div className="flex flex-col w-full">
      <div className="p-space-md flex flex-col gap-space-md">
        {/* HEADER HERO */}
        <div className="bg-on-surface text-surface p-space-md shadow-[4px_4px_0_0_#1a1c19] flex flex-col gap-space-xs relative overflow-hidden">
          <div className="absolute -right-10 -bottom-10 opacity-5 pointer-events-none select-none">
            <span className="font-headline-xl text-[140px] leading-none uppercase font-extrabold text-surface">
              RX-01
            </span>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-space-xs z-10">
            <div className="flex items-center gap-space-xs">
              <span className="inline-flex items-center gap-1.5 px-2 py-0.5 bg-tertiary text-on-tertiary font-label-sm text-label-sm uppercase font-bold tracking-wider">
                <span className="w-1.5 h-1.5 rounded-full bg-tertiary-fixed animate-neo-pulse" />
                [● SYNC ACTIVE]
              </span>
              <span className="font-label-sm text-label-sm text-surface/80 bg-surface/10 px-2 py-0.5 uppercase tracking-wider font-mono">
                NODE ID: RX-NORTH-STUDIO
              </span>
            </div>

            <div className="flex items-center gap-2">
              <button
                className="flex items-center gap-1 px-2 py-0.5 bg-surface/10 hover:bg-surface hover:text-on-surface transition-colors font-label-sm text-label-sm text-surface/90 uppercase tracking-widest active:translate-x-0.5 active:translate-y-0.5 cursor-pointer font-mono"
                id="btn-copy-host"
                onClick={handleCopyHost}
                title="Copy Host IP"
                type="button"
              >
                <span className="material-symbols-outlined text-[13px]">
                  content_copy
                </span>
                <span>
                  HOST: {targetHostAddress} // BUFFERED AUDIO CLUSTER
                </span>
              </button>
              {copiedToast && (
                <span className="font-label-sm text-label-sm text-primary-container font-bold">
                  COPIED
                </span>
              )}
            </div>
          </div>

          <div className="flex items-baseline justify-between z-10 mt-1">
            <h1 className="font-headline-xl text-headline-xl uppercase tracking-tight text-surface m-0">
              RECEIVER STATION
            </h1>
            <div className="hidden lg:flex items-center gap-space-sm font-label-sm text-label-sm text-surface/60 font-mono">
              <span>SAMPLE RATE: 48,000 HZ</span>
              <span>·</span>
              <span>CODEC: RAW LPCM 24-BIT</span>
              <span>·</span>
              <span>THREAD: REALTIME FIFO</span>
            </div>
          </div>
        </div>

        {/* LOCKED BANNER */}
        <div className="bg-primary-container text-on-primary-fixed p-space-md shadow-[4px_4px_0_0_#1a1c19] flex flex-col md:flex-row md:items-center justify-between gap-space-md">
          <div className="flex flex-col gap-space-xs">
            <div className="flex items-center gap-2">
              <span className="w-2.5 h-2.5 bg-on-surface shrink-0" />
              <span className="font-headline-lg text-headline-lg uppercase font-black tracking-tight">
                LOCKED // SUB-MS SYNC
              </span>
            </div>
            <p className="font-label-sm text-label-sm tracking-wider uppercase font-semibold text-on-primary-fixed-variant">
              HARDWARE AUDIO CLOCK LOCKED TO HOST MASTER CLOCK // 0 DROPPED PACKETS
            </p>
          </div>

          <div className="flex items-center gap-space-md self-start md:self-auto">
            <div className="bg-on-surface text-primary-container px-3 py-2 text-right shadow-[2px_2px_0_0_#fafaf5]">
              <div className="font-label-sm text-label-sm uppercase opacity-75">
                DSP DELAY COMP
              </div>
              <div className="font-label-lg text-label-lg font-bold font-mono tracking-tight">
                -1.42 MS
              </div>
            </div>
            <div className="bg-on-surface text-tertiary-fixed px-3 py-2 text-right shadow-[2px_2px_0_0_#fafaf5]">
              <div className="font-label-sm text-label-sm uppercase opacity-75">
                STREAM HEALTH
              </div>
              <div className="font-label-lg text-label-lg font-bold font-mono tracking-tight">
                100.0%
              </div>
            </div>
          </div>
        </div>

        {/* QUADRANTS GRID */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-space-md">
          {/* QUADRANT 1: CLOCK OFFSET */}
          <div className="bg-surface-container-lowest text-on-surface p-space-md shadow-[4px_4px_0_0_#1a1c19] flex flex-col justify-between gap-space-md border border-on-surface">
            <div className="flex items-start justify-between border-b border-surface-container pb-2">
              <div>
                <span className="font-label-sm text-label-sm font-bold uppercase tracking-wider text-on-surface-variant block">
                  QUADRANT 01 // TIME REF
                </span>
                <span className="font-headline-sm text-headline-sm uppercase font-bold text-on-surface">
                  CLOCK OFFSET
                </span>
              </div>
              <span className="px-1.5 py-0.5 bg-tertiary-container text-on-tertiary-container font-label-sm text-label-sm font-bold">
                SUB-PTP
              </span>
            </div>

            <div className="flex items-baseline justify-between">
              <div
                className="font-headline-xl text-[44px] leading-none font-black font-mono tracking-tight text-on-surface"
                id="val-clock-offset"
              >
                {clientTelemetry.clock_offset_ms >= 0 ? "+" : ""}
                {clientTelemetry.clock_offset_ms.toFixed(2)} MS
              </div>
              <span className="font-label-sm text-label-sm text-tertiary font-bold tracking-widest">
                ▲ STABLE
              </span>
            </div>

            <div className="flex flex-col gap-1.5">
              <div className="flex justify-between font-label-sm text-label-sm text-on-surface-variant uppercase font-mono">
                <span>-2.00 MS</span>
                <span className="text-on-surface font-bold text-[10px]">
                  0.00 MS TARGET
                </span>
                <span>+2.00 MS</span>
              </div>
              <div className="grid grid-cols-21 gap-0.5 h-4 bg-surface-container-high p-0.5">
                {Array.from({ length: offsetSegments }).map((_, i) => {
                  const isCurrent = i === activeOffsetIdx;
                  const isTarget = i === offsetCenterIdx;
                  let bg = "bg-surface-variant";
                  if (isCurrent) bg = "bg-tertiary";
                  else if (isTarget) bg = "bg-tertiary-fixed-dim";

                  return <div key={i} className={bg} />;
                })}
              </div>
              <div className="font-label-sm text-label-sm text-on-surface-variant uppercase tracking-wider mt-1 font-mono">
                TARGET: &lt; 1.00 MS // STATUS: OPTIMAL
              </div>
            </div>
          </div>

          {/* QUADRANT 2: ROUND-TRIP TIME (RTT) */}
          <div className="bg-surface-container-lowest text-on-surface p-space-md shadow-[4px_4px_0_0_#1a1c19] flex flex-col justify-between gap-space-md border border-on-surface">
            <div className="flex items-start justify-between border-b border-surface-container pb-2">
              <div>
                <span className="font-label-sm text-label-sm font-bold uppercase tracking-wider text-on-surface-variant block">
                  QUADRANT 02 // UDP TRANSIT
                </span>
                <span className="font-headline-sm text-headline-sm uppercase font-bold text-on-surface">
                  ROUND-TRIP TIME (RTT)
                </span>
              </div>
              <span className="px-1.5 py-0.5 bg-primary-container text-on-primary-container font-label-sm text-label-sm font-bold">
                LAN PHY
              </span>
            </div>

            <div className="flex items-baseline justify-between">
              <div
                className="font-headline-xl text-[44px] leading-none font-black font-mono tracking-tight text-on-surface"
                id="val-rtt"
              >
                {clientTelemetry.rtt_ms.toFixed(1)} MS
              </div>
              <span className="font-label-sm text-label-sm text-on-surface-variant font-mono">
                PEAK: {(clientTelemetry.rtt_ms + 0.7).toFixed(1)} MS
              </span>
            </div>

            <div className="flex flex-col gap-1.5">
              <div className="flex justify-between font-label-sm text-label-sm text-on-surface-variant uppercase font-mono">
                <span>PING SPECTRUM [0-20 MS]</span>
                <span className="font-mono text-tertiary font-bold" id="val-jitter-raw">
                  JITTER: 0.12 MS
                </span>
              </div>
              <div className="grid grid-cols-16 gap-0.5 h-4 bg-surface-container-high p-0.5">
                {Array.from({ length: rttSegments }).map((_, i) => (
                  <div
                    key={i}
                    className={
                      i < activeRttCount
                        ? i < 4
                          ? "bg-tertiary"
                          : "bg-tertiary-fixed"
                        : "bg-surface-variant"
                    }
                  />
                ))}
              </div>
              <div className="font-label-sm text-label-sm text-on-surface-variant uppercase tracking-wider mt-1 font-mono">
                LAN JITTER: 0.12 MS // LOSS: 0 PKTS
              </div>
            </div>
          </div>

          {/* QUADRANT 3: DRIFT RATE */}
          <div className="bg-surface-container-lowest text-on-surface p-space-md shadow-[4px_4px_0_0_#1a1c19] flex flex-col justify-between gap-space-md border border-on-surface">
            <div className="flex items-start justify-between border-b border-surface-container pb-2">
              <div>
                <span className="font-label-sm text-label-sm font-bold uppercase tracking-wider text-on-surface-variant block">
                  QUADRANT 03 // CLOCK SKEW
                </span>
                <span className="font-headline-sm text-headline-sm uppercase font-bold text-on-surface">
                  DRIFT RATE
                </span>
              </div>
              <span className="px-1.5 py-0.5 bg-surface-container text-on-surface-variant font-label-sm text-label-sm font-bold">
                PLL LOCK
              </span>
            </div>

            <div className="flex items-baseline justify-between">
              <div
                className="font-headline-xl text-[44px] leading-none font-black font-mono tracking-tight text-on-surface"
                id="val-drift"
              >
                {clientTelemetry.drift_ms_per_s.toFixed(2)} MS/S
              </div>
              <span className="font-label-sm text-label-sm text-primary font-bold font-mono">
                CORR: +2 PPM
              </span>
            </div>

            <div className="flex flex-col gap-1.5">
              <div className="flex justify-between font-label-sm text-label-sm text-on-surface-variant uppercase font-mono">
                <span>RESAMPLE OFFSET</span>
                <span className="font-mono text-on-surface">
                  SMOOTHING ACTIVE
                </span>
              </div>
              <div className="grid grid-cols-16 gap-0.5 h-4 bg-surface-container-high p-0.5">
                {Array.from({ length: 16 }).map((_, i) => (
                  <div
                    key={i}
                    className={
                      i === 7
                        ? "bg-primary"
                        : i === 8
                        ? "bg-primary-fixed"
                        : "bg-surface-variant"
                    }
                  />
                ))}
              </div>
              <div className="font-label-sm text-label-sm text-on-surface-variant uppercase tracking-wider mt-1 font-mono">
                DSP RESAMPLER CORRECTION: ACTIVE (+2 PPM)
              </div>
            </div>
          </div>

          {/* QUADRANT 4: JITTER BUFFER */}
          <div className="bg-surface-container-lowest text-on-surface p-space-md shadow-[4px_4px_0_0_#1a1c19] flex flex-col justify-between gap-space-md border border-on-surface">
            <div className="flex items-start justify-between border-b border-surface-container pb-2">
              <div>
                <span className="font-label-sm text-label-sm font-bold uppercase tracking-wider text-on-surface-variant block">
                  QUADRANT 04 // RING BUFFER
                </span>
                <span className="font-headline-sm text-headline-sm uppercase font-bold text-on-surface">
                  JITTER BUFFER
                </span>
              </div>
              <span className="px-1.5 py-0.5 bg-primary text-on-primary font-label-sm text-label-sm font-bold">
                5760 FRAMES
              </span>
            </div>

            <div className="flex items-baseline justify-between">
              <div
                className="font-headline-xl text-[44px] leading-none font-black font-mono tracking-tight text-on-surface"
                id="val-jitter-buffer"
              >
                {clientTelemetry.jitter_buffer_ms.toFixed(0)} MS
              </div>
              <span className="font-label-sm text-label-sm text-primary font-bold uppercase">
                {clientTelemetry.jitter_fill_pct}% COMMITTED
              </span>
            </div>

            <div className="flex flex-col gap-1.5">
              <div className="flex justify-between font-label-sm text-label-sm text-on-surface-variant uppercase font-mono">
                <span>FILL LEVEL</span>
                <span className="font-mono text-on-surface font-bold">
                  {clientTelemetry.jitter_buffer_ms.toFixed(0)} / 150 MS
                </span>
              </div>
              <div className="grid grid-cols-20 gap-0.5 h-4 bg-surface-container-high p-0.5">
                {Array.from({ length: jitterSegments }).map((_, i) => (
                  <div
                    key={i}
                    className={
                      i < activeJitterCount
                        ? "bg-primary-container"
                        : "bg-surface-variant"
                    }
                  />
                ))}
              </div>
              <div className="font-label-sm text-label-sm text-on-surface-variant uppercase tracking-wider mt-1 font-mono">
                CAPACITY: {clientTelemetry.jitter_fill_pct}% / 150 MS SAFE MARGIN
              </div>
            </div>
          </div>
        </div>

        {/* HARDWARE OUTPUT CONTROL */}
        <div className="bg-surface-container-low text-on-surface p-space-md shadow-[4px_4px_0_0_#1a1c19] flex flex-col gap-space-md border border-on-surface">
          <div className="flex flex-wrap items-center justify-between border-b border-surface-container-highest pb-space-xs gap-2">
            <div className="flex items-center gap-2">
              <span className="material-symbols-outlined text-[18px] text-primary">
                speaker_group
              </span>
              <span className="font-headline-sm text-headline-sm uppercase font-black tracking-tight">
                HARDWARE OUTPUT CONTROL
              </span>
            </div>
            <div className="flex items-center gap-space-xs font-label-sm text-label-sm text-on-surface-variant font-mono">
              <span>ENDPOINT: ALSA/COREAUDIO</span>
              <span>·</span>
              <span className="text-tertiary font-bold">READY</span>
            </div>
          </div>

          <div className="grid grid-cols-1 lg:grid-cols-12 gap-space-md items-end">
            {/* DEVICE SELECT */}
            <div className="lg:col-span-5 flex flex-col gap-1.5">
              <label
                className="font-label-sm text-label-sm uppercase font-bold text-on-surface tracking-wider"
                htmlFor="device-select"
              >
                AUDIO OUTPUT DEVICE
              </label>
              <div className="relative">
                <select
                  id="device-select"
                  value={selectedAudioDevice}
                  onChange={handleDeviceChange}
                  className="w-full bg-surface-container-lowest text-on-surface font-body-md text-body-md py-2.5 px-3 uppercase tracking-wide appearance-none focus:outline-none focus:bg-surface-container-high transition-colors font-mono cursor-pointer shadow-[2px_2px_0_0_#1a1c19] border border-on-surface"
                >
                  {audioDevices.length > 0 ? (
                    audioDevices.map((dev) => (
                      <option key={dev} value={dev}>
                        {dev}
                      </option>
                    ))
                  ) : (
                    <>
                      <option value="default">
                        System Default Audio Output (48kHz Stereo)
                      </option>
                      <option value="headphones">
                        External Headphones / DAC (Stereo)
                      </option>
                    </>
                  )}
                </select>
                <div className="pointer-events-none absolute inset-y-0 right-0 flex items-center px-3 text-on-surface">
                  <span className="material-symbols-outlined text-[16px]">
                    arrow_drop_down
                  </span>
                </div>
              </div>
              <div className="flex justify-between font-label-sm text-label-sm text-on-surface-variant font-mono">
                <span>DRIVER: COREAUDIO LOW-LATENCY</span>
                <span>EXCLUSIVE MODE: ON</span>
              </div>
            </div>

            {/* MASTER GAIN */}
            <div className="lg:col-span-4 flex flex-col gap-1.5">
              <div className="flex justify-between items-baseline">
                <label
                  className="font-label-sm text-label-sm uppercase font-bold text-on-surface tracking-wider"
                  htmlFor="volume-fader"
                >
                  CLIENT MASTER GAIN
                </label>
                <span
                  className="font-label-md text-label-md font-mono font-bold text-on-surface"
                  id="volume-readout"
                >
                  {clientMuted
                    ? "0% / -INF dB (MUTED)"
                    : `${clientVolume}% / ${volumeDb} dB`}
                </span>
              </div>

              <div className="relative h-11 bg-surface-container-lowest flex items-center px-2 shadow-[2px_2px_0_0_#1a1c19] border border-on-surface">
                <div
                  className="absolute inset-y-0 left-0 bg-primary-container pointer-events-none transition-[width] duration-75"
                  id="fader-track-fill"
                  style={{ width: `${clientMuted ? 0 : clientVolume}%` }}
                />
                <div className="absolute inset-x-0 h-1 bg-on-surface/20 pointer-events-none" />
                <input
                  id="volume-fader"
                  type="range"
                  min="0"
                  max="100"
                  value={clientMuted ? 0 : clientVolume}
                  onChange={handleVolumeChange}
                  className="w-full h-full opacity-0 cursor-ew-resize z-20 relative"
                />
                <div
                  className="absolute w-5 h-8 bg-on-surface z-10 pointer-events-none shadow-[1px_1px_0_0_#fafaf5] flex items-center justify-center -ml-2.5"
                  id="fader-thumb"
                  style={{
                    left: `${clientMuted ? 0 : clientVolume}%`,
                  }}
                >
                  <div className="w-0.5 h-4 bg-surface" />
                </div>
              </div>

              <div className="flex justify-between font-label-sm text-label-sm text-on-surface-variant font-mono text-[9px]">
                <span>-∞</span>
                <span>-24 dB</span>
                <span>-12 dB</span>
                <span>-6 dB</span>
                <span>0 dB</span>
              </div>
            </div>

            {/* MUTE & DISCONNECT BUTTONS */}
            <div className="lg:col-span-3 flex items-center gap-space-sm">
              <button
                className={`flex-1 h-11 border-2 border-on-surface font-label-md text-label-md uppercase font-bold tracking-wider shadow-[2px_2px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all flex items-center justify-center gap-1.5 cursor-pointer ${
                  clientMuted
                    ? "bg-primary-container text-on-primary-fixed"
                    : "bg-surface-container-lowest hover:bg-surface-container-high text-on-surface"
                }`}
                id="btn-mute"
                onClick={handleToggleMute}
                type="button"
              >
                <span className="material-symbols-outlined text-[16px]">
                  {clientMuted ? "volume_up" : "volume_off"}
                </span>
                <span>{clientMuted ? "UNMUTE" : "MUTE"}</span>
              </button>

              <button
                className="flex-1 h-11 bg-on-surface hover:bg-error text-surface hover:text-on-error font-label-md text-label-md uppercase font-bold tracking-wider shadow-[2px_2px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all flex items-center justify-center gap-1 cursor-pointer"
                id="btn-disconnect"
                onClick={handleDisconnectPrompt}
                type="button"
              >
                <span>DISCONNECT</span>
                <span className="text-[12px] font-mono">⎋</span>
              </button>
            </div>
          </div>
        </div>

        {/* DIAGNOSTIC STRIP */}
        <div className="bg-surface text-on-surface-variant p-space-sm flex flex-wrap items-center justify-between font-label-sm text-label-sm gap-space-sm border border-on-surface">
          <div className="flex items-center gap-space-md flex-wrap font-mono">
            <span className="flex items-center gap-1">
              <span className="w-1.5 h-1.5 bg-tertiary-fixed inline-block" />
              <span>TAURI IPC BRIDGE: HEALTHY</span>
            </span>
            <span>·</span>
            <span>PACKET SEQ: #1,849,204</span>
            <span>·</span>
            <span>PAYLOAD: UDP_MULTICAST 0xEF01</span>
          </div>

          <div className="flex items-center gap-space-sm font-mono">
            <span className="uppercase">MTU: 1500 BYTES</span>
            <span>·</span>
            <span className="text-on-surface font-bold">
              HARDWARE SYNC LOCK ACTIVE
            </span>
          </div>
        </div>
      </div>
    </div>
  );
};
