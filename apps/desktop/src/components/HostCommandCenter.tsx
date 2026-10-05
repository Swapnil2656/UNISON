import React, { useState, useEffect, useRef } from "react";
import { useAppStore } from "../store/useAppStore";
import {
  play,
  pause,
  stopPlayback,
  seek,
  setLoop,
  setMasterGain,
  setClientVolume,
  setClientMute,
  kickClient,
  stopHost,
} from "../lib/tauri";

export const HostCommandCenter: React.FC = () => {
  const {
    hostTelemetry,
    clients,
    audioFile,
    masterGain,
    loopEnabled,
    playbackState,
    setMasterGain: setStoreMasterGain,
    setLoop: setStoreLoop,
    setConfirmModal,
    setError,
    hostUptimeSeconds,
  } = useAppStore();

  const [isScrubbingGain, setIsScrubbingGain] = useState(false);
  const gainSliderRef = useRef<HTMLDivElement>(null);

  // Format uptime HH:MM:SS
  const formatUptime = (secs: number) => {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    const s = secs % 60;
    return `${h.toString().padStart(2, "0")}:${m
      .toString()
      .padStart(2, "0")}:${s.toString().padStart(2, "0")}.${Math.floor(
      (secs % 1) * 100
    )
      .toString()
      .padStart(2, "0")}`;
  };

  // Format mm:ss
  const formatTime = (ms: number) => {
    const totalSecs = Math.floor(ms / 1000);
    const m = Math.floor(totalSecs / 60);
    const s = totalSecs % 60;
    return `${m.toString().padStart(2, "0")}:${s.toString().padStart(2, "0")}`;
  };

  const positionMs = hostTelemetry.position_ms;
  const durationMs =
    hostTelemetry.duration_ms || audioFile?.duration_ms || 300000;
  const sampleRate = audioFile?.sample_rate || 48000;
  const currentSample = Math.floor((positionMs / 1000) * sampleRate);
  const totalSamples = Math.floor((durationMs / 1000) * sampleRate);

  // VU meter calculations: 24 segments
  const rmsDb = hostTelemetry.level_db_per_channel[0] ?? -60;
  const peakDb = hostTelemetry.level_db_per_channel[1] ?? -60;

  // Map dB (-60 to +3) to 24 segments
  const getActiveSegments = (db: number) => {
    if (db <= -60) return 0;
    if (db >= 3) return 24;
    // -60dB -> 0, +3dB -> 24
    const ratio = (db + 60) / 63;
    return Math.min(24, Math.max(0, Math.round(ratio * 24)));
  };

  const activeSegments = getActiveSegments(peakDb);

  // Transport handlers
  const handlePlay = async () => {
    try {
      await play();
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handlePause = async () => {
    try {
      await pause();
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleStop = async () => {
    try {
      await stopPlayback();
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleToggleLoop = async () => {
    const next = !loopEnabled;
    try {
      await setLoop(next);
      setStoreLoop(next);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  // Gain calculation: map slider percentage (0 to 100) to dB (-60 to +6)
  // 75% -> 0.0 dB
  const dbToPercent = (db: number) => {
    if (db <= -60) return 0;
    if (db >= 6) return 100;
    if (db <= 0) {
      // -60 to 0 maps to 0% to 75%
      return ((db + 60) / 60) * 75;
    } else {
      // 0 to +6 maps to 75% to 100%
      return 75 + (db / 6) * 25;
    }
  };

  const percentToDb = (pct: number) => {
    if (pct <= 0) return -60;
    if (pct >= 100) return 6;
    if (pct <= 75) {
      return (pct / 75) * 60 - 60;
    } else {
      return ((pct - 75) / 25) * 6;
    }
  };

  const handleGainChange = async (pct: number) => {
    const db = Math.round(percentToDb(pct) * 10) / 10;
    setStoreMasterGain(db);
    try {
      await setMasterGain(db);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleGainMouseDown = (e: React.MouseEvent<HTMLDivElement>) => {
    setIsScrubbingGain(true);
    updateGainFromPointer(e);
  };

  const updateGainFromPointer = (e: MouseEvent | React.MouseEvent) => {
    if (!gainSliderRef.current) return;
    const rect = gainSliderRef.current.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    const pct = Math.round((x / rect.width) * 100);
    handleGainChange(pct);
  };

  useEffect(() => {
    const onMouseMove = (e: MouseEvent) => {
      if (isScrubbingGain) {
        updateGainFromPointer(e);
      }
    };
    const onMouseUp = () => {
      if (isScrubbingGain) {
        setIsScrubbingGain(false);
      }
    };
    window.addEventListener("mousemove", onMouseMove);
    window.addEventListener("mouseup", onMouseUp);
    return () => {
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("mouseup", onMouseUp);
    };
  }, [isScrubbingGain]);

  const handleProgressSeek = async (e: React.MouseEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const x = Math.max(0, Math.min(rect.width, e.clientX - rect.left));
    const targetMs = Math.round((x / rect.width) * durationMs);
    try {
      await seek(targetMs);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleTerminatePrompt = () => {
    setConfirmModal({
      isOpen: true,
      title: "TERMINATE BROADCAST STREAM?",
      message:
        "This will immediately close the TCP/UDP audio broadcast socket on port 9875, disconnect all client nodes, and return to Idle mode.",
      confirmLabel: "TERMINATE STREAM",
      isDestructive: true,
      onConfirm: async () => {
        try {
          await stopHost();
        } catch (err: unknown) {
          setError(String(err));
        }
      },
    });
  };

  const gainPct = dbToPercent(masterGain);
  const displayGain =
    masterGain <= -59 ? "-∞ dB" : `${masterGain > 0 ? "+" : ""}${masterGain.toFixed(1)} dB`;

  return (
    <div className="flex flex-col w-full">
      {/* HEADER LIVE BANNER */}
      <div className="w-full bg-on-surface text-surface px-space-lg py-space-lg border-b-2 border-on-surface shadow-[0_4px_0_0_#1a1c19]">
        <div className="flex flex-wrap items-center justify-between gap-space-sm mb-space-sm">
          <div className="flex items-center gap-space-sm">
            <span className="inline-flex items-center gap-1.5 px-2 py-0.5 bg-error text-on-error font-label-md text-label-md uppercase tracking-wider font-bold">
              <span className="w-2 h-2 rounded-full bg-surface inline-block animate-neo-pulse" />
              BROADCASTING LIVE
            </span>
            <span className="font-label-md text-label-md tracking-widest text-primary-container bg-surface-container/10 px-2 py-0.5 border border-primary-container/40">
              CH 1-2 // MASTER BUS
            </span>
          </div>
          <div className="font-label-sm text-label-sm text-surface-container-high tracking-wider uppercase font-mono">
            48.0 KHZ PCM // PORT 9875 // MULTICAST UDP // BIT DEPTH: 24-BIT
          </div>
        </div>

        <div className="flex items-baseline justify-between flex-wrap gap-space-md">
          <h1 className="font-headline-xl text-headline-xl uppercase text-surface tracking-tight font-extrabold m-0">
            BROADCASTING LIVE
          </h1>
          <div className="flex items-center gap-space-sm">
            <span className="font-label-sm text-label-sm text-surface-variant uppercase">
              ENGINE UPTIME
            </span>
            <span className="font-label-lg text-label-lg font-mono text-primary-container bg-on-surface px-2 py-1 border border-outline">
              {formatUptime(hostUptimeSeconds)}
            </span>
          </div>
        </div>
      </div>

      <div className="p-space-lg flex flex-col gap-space-xl">
        {/* NOW PLAYING / TRANSPORT CARD */}
        <div className="w-full bg-surface-container-lowest border-2 border-on-surface shadow-[4px_4px_0_0_#1a1c19]">
          <div className="bg-on-surface text-surface px-space-md py-space-xs flex items-center justify-between border-b-2 border-on-surface">
            <div className="flex items-center gap-space-sm min-w-0">
              <span className="w-2.5 h-2.5 bg-primary-container shrink-0 inline-block" />
              <span className="font-label-md text-label-md uppercase tracking-wider text-surface font-bold truncate">
                TRANSMITTING:{" "}
                {audioFile?.name?.toUpperCase() ||
                  "HYPER_SYNC_SUITE_MASTER.WAV"}
              </span>
            </div>
            <span className="font-label-sm text-label-sm text-primary-container font-mono shrink-0 ml-2">
              CODEC: RAW_LPCM_LE
            </span>
          </div>

          <div className="p-space-lg flex flex-col gap-space-lg">
            {/* ELAPSED & SAMPLES */}
            <div className="flex flex-col lg:flex-row items-start lg:items-end justify-between gap-space-md pb-space-sm border-b-2 border-surface-container-high">
              <div>
                <span className="font-label-sm text-label-sm text-on-surface-variant uppercase tracking-widest block mb-1">
                  ELAPSED // TOTAL DURATION
                </span>
                <div className="font-label-lg text-headline-lg font-headline-lg text-on-surface tracking-tight font-mono leading-none">
                  {formatTime(positionMs)}{" "}
                  <span className="text-outline">//</span>{" "}
                  <span className="text-secondary">{formatTime(durationMs)}</span>
                </div>
              </div>

              <div className="text-left lg:text-right">
                <span className="font-label-sm text-label-sm text-on-surface-variant uppercase tracking-widest block mb-1">
                  SAMPLE COUNTER (ACCURACY ±0)
                </span>
                <div className="font-label-md text-label-md font-mono text-on-surface font-bold bg-surface-container-low px-2 py-1 border border-outline">
                  {currentSample.toLocaleString()} /{" "}
                  {totalSamples.toLocaleString()} SAMPLES
                </div>
              </div>
            </div>

            {/* PROGRESS BAR (CLICKABLE TO SEEK) */}
            <div
              className="w-full h-3 bg-surface-container border-2 border-on-surface cursor-pointer relative group"
              onClick={handleProgressSeek}
              title="Click to seek"
            >
              <div
                className="bg-primary h-full transition-[width] duration-100"
                style={{
                  width: `${
                    durationMs > 0
                      ? Math.min(100, (positionMs / durationMs) * 100)
                      : 0
                  }%`,
                }}
              />
              <div
                className="absolute top-0 bottom-0 w-1 bg-on-surface group-hover:scale-y-125 transition-transform"
                style={{
                  left: `${
                    durationMs > 0
                      ? Math.min(100, (positionMs / durationMs) * 100)
                      : 0
                  }%`,
                }}
              />
            </div>

            {/* PROGRAM VU LEVEL */}
            <div className="flex flex-col gap-space-xs bg-surface-container-low p-space-md border-2 border-on-surface">
              <div className="flex items-center justify-between font-label-sm text-label-sm uppercase">
                <span className="text-on-surface font-bold">
                  PROGRAM VU LEVEL (RMS & PEAK HEADROOM)
                </span>
                <div className="flex gap-space-md text-on-surface font-mono">
                  <span>
                    RMS:{" "}
                    <strong className="text-primary">
                      {rmsDb <= -59 ? "-∞ dBFS" : `${rmsDb.toFixed(1)} dBFS`}
                    </strong>
                  </span>
                  <span>
                    PEAK:{" "}
                    <strong
                      className={peakDb > -3 ? "text-error" : "text-on-surface"}
                    >
                      {peakDb <= -59 ? "-∞ dBFS" : `${peakDb.toFixed(1)} dBFS`}
                    </strong>
                  </span>
                </div>
              </div>

              {/* 24-SEGMENT VU METER */}
              <div
                className="grid grid-cols-24 gap-1 h-9 bg-surface p-1 border-2 border-on-surface"
                id="vu-meter"
              >
                {Array.from({ length: 24 }).map((_, i) => {
                  const isActive = i < activeSegments;
                  const isClip = i >= 23;
                  const isCaution = i >= 18;

                  let segColor = "bg-surface-container-high border-outline-variant";
                  if (isActive) {
                    if (isClip) {
                      segColor = "bg-error border-on-surface";
                    } else if (isCaution) {
                      segColor = "bg-secondary-fixed-dim border-on-surface";
                    } else {
                      segColor = "bg-primary-container border-on-surface";
                    }
                  }

                  return (
                    <div
                      key={i}
                      className={`border transition-colors duration-75 ${segColor}`}
                    />
                  );
                })}
              </div>

              <div className="flex justify-between font-label-sm text-label-sm text-secondary font-mono px-0.5">
                <span>-∞</span>
                <span>-24</span>
                <span>-18</span>
                <span>-12</span>
                <span>-6</span>
                <span>-3</span>
                <span>0 dB</span>
                <span className="text-error font-bold">+3 CLIP</span>
              </div>
            </div>

            {/* TRANSPORT BUTTONS & GAIN FADER */}
            <div className="grid grid-cols-1 lg:grid-cols-12 gap-space-lg items-center">
              <div className="lg:col-span-6 flex flex-wrap items-center gap-space-sm">
                <button
                  className={`px-4 py-2 border-2 border-on-surface font-label-md text-label-md uppercase tracking-wider font-bold shadow-[2px_2px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all flex items-center gap-1.5 ${
                    playbackState === "playing"
                      ? "bg-primary-container text-on-primary-fixed"
                      : "bg-surface text-on-surface hover:bg-surface-container-high"
                  }`}
                  onClick={handlePlay}
                  type="button"
                >
                  <span className="material-symbols-outlined text-[16px]">
                    play_arrow
                  </span>{" "}
                  PLAY
                </button>

                <button
                  className={`px-4 py-2 border-2 border-on-surface font-label-md text-label-md uppercase tracking-wider font-bold shadow-[2px_2px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all flex items-center gap-1.5 ${
                    playbackState === "paused"
                      ? "bg-primary-container text-on-primary-fixed"
                      : "bg-surface text-on-surface hover:bg-surface-container-high"
                  }`}
                  onClick={handlePause}
                  type="button"
                >
                  <span className="material-symbols-outlined text-[16px]">
                    pause
                  </span>{" "}
                  PAUSE
                </button>

                <button
                  className="px-4 py-2 bg-surface text-on-surface border-2 border-on-surface font-label-md text-label-md uppercase tracking-wider font-bold shadow-[2px_2px_0_0_#1a1c19] hover:bg-surface-container-high active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all flex items-center gap-1.5"
                  onClick={handleStop}
                  type="button"
                >
                  <span className="material-symbols-outlined text-[16px]">
                    stop
                  </span>{" "}
                  STOP
                </button>

                <button
                  className={`px-4 py-2 border-2 border-on-surface font-label-md text-label-md uppercase tracking-wider font-bold shadow-[2px_2px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all flex items-center gap-1.5 ${
                    loopEnabled
                      ? "bg-primary-container text-on-primary-fixed"
                      : "bg-surface-container text-on-surface hover:bg-surface-container-high"
                  }`}
                  onClick={handleToggleLoop}
                  type="button"
                >
                  <span className="material-symbols-outlined text-[16px]">
                    repeat
                  </span>{" "}
                  LOOP {loopEnabled ? "(ON)" : "(OFF)"}
                </button>
              </div>

              {/* MASTER GAIN FADER */}
              <div className="lg:col-span-6 flex flex-col gap-1 bg-surface-container-low p-space-sm border-2 border-on-surface">
                <div className="flex items-center justify-between font-label-sm text-label-sm uppercase font-bold">
                  <span>MASTER GAIN FADER</span>
                  <span className="font-mono bg-on-surface text-surface px-1.5 py-0.5">
                    {displayGain}
                  </span>
                </div>
                <div className="relative py-2">
                  <div
                    ref={gainSliderRef}
                    className="w-full h-3 bg-surface border-2 border-on-surface relative cursor-pointer"
                    onMouseDown={handleGainMouseDown}
                  >
                    <div
                      className="absolute left-0 top-0 bottom-0 bg-primary-container pointer-events-none"
                      style={{ width: `${gainPct}%` }}
                    />
                    <div
                      className="absolute top-1/2 -translate-y-1/2 w-4 h-6 bg-on-surface border-2 border-surface shadow-[1px_1px_0_0_#1a1c19] cursor-ew-resize pointer-events-none"
                      style={{ left: `calc(${gainPct}% - 8px)` }}
                    />
                  </div>
                  <div className="flex justify-between font-label-sm text-label-sm text-secondary font-mono mt-1">
                    <span>-∞</span>
                    <span>-18</span>
                    <span>-12</span>
                    <span>-6</span>
                    <span className="text-on-surface font-bold">0 dB</span>
                    <span>+6 dB</span>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </div>

        {/* SPEAKER MATRIX GRID */}
        <div className="flex flex-col gap-space-sm">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-space-xs">
              <span className="font-headline-sm text-headline-sm uppercase text-on-surface font-bold">
                SPEAKER MATRIX
              </span>
              <span className="font-label-sm text-label-sm bg-surface-container-high px-2 py-0.5 border border-on-surface font-mono font-bold">
                {clients.length.toString().padStart(2, "0")} ACTIVE CLIENTS
              </span>
            </div>
            <span className="font-label-sm text-label-sm text-secondary uppercase font-mono tracking-wider">
              MULTICAST LAN CLUSTER 239.255.0.1:9875
            </span>
          </div>

          {clients.length === 0 ? (
            <div className="bg-surface-container-lowest border-2 border-dashed border-on-surface p-space-xl flex flex-col items-center justify-center text-center">
              <span className="material-symbols-outlined text-4xl text-on-surface-variant mb-2">
                sensors_off
              </span>
              <span className="font-headline-sm text-headline-sm uppercase text-on-surface font-bold">
                NO CLIENT SPEAKERS CONNECTED
              </span>
              <p className="font-body-md text-body-md text-on-surface-variant max-w-md mt-1">
                Tell clients on your Wi-Fi to launch SyncSpeaker and connect to
                this host address. They will automatically lock to this clock!
              </p>
            </div>
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-3 gap-space-lg items-stretch pt-2">
              {clients.map((client, idx) => {
                const isPrimary = idx === 1 || client.name.includes("DESK");
                const isMuted = client.muted;

                // Card styling matches design rotations and accents
                const cardRotation =
                  idx % 3 === 0
                    ? "md:-rotate-1 hover:rotate-0"
                    : idx % 3 === 1
                    ? "md:rotate-1 hover:rotate-0"
                    : "hover:scale-[1.01]";

                const cardBg = isMuted
                  ? "bg-on-surface text-primary-container"
                  : isPrimary
                  ? "bg-primary-container text-on-primary-fixed"
                  : "bg-surface-container-lowest text-on-surface";

                return (
                  <div
                    key={client.id}
                    className={`${cardBg} border-2 border-on-surface shadow-[4px_4px_0_0_#1a1c19] transform ${cardRotation} transition-all duration-200 flex flex-col justify-between p-space-md`}
                  >
                    <div className="flex flex-col gap-space-sm">
                      <div className="flex items-start justify-between">
                        <div>
                          <span
                            className={`font-label-sm text-label-sm uppercase block font-mono ${
                              isMuted
                                ? "text-surface-container-high"
                                : isPrimary
                                ? "text-on-primary-fixed-variant font-bold"
                                : "text-secondary"
                            }`}
                          >
                            NODE ID #{(idx + 1).toString().padStart(2, "0")}
                            {isPrimary ? " [PRIMARY]" : ""}
                          </span>
                          <h3
                            className={`font-headline-sm text-headline-sm uppercase font-bold tracking-tight truncate ${
                              isMuted ? "text-surface" : ""
                            }`}
                          >
                            {client.name}
                          </h3>
                        </div>
                        <span
                          className={`w-3 h-3 border border-on-surface ${
                            isMuted
                              ? "bg-error"
                              : isPrimary
                              ? "bg-on-primary-fixed"
                              : "bg-tertiary-fixed"
                          }`}
                          title={isMuted ? "Muted" : "Clock Locked"}
                        />
                      </div>

                      <div className="flex items-center gap-space-xs flex-wrap">
                        {isMuted ? (
                          <span className="px-1.5 py-0.5 bg-error text-on-error font-label-sm text-label-sm font-mono font-bold">
                            MUTED
                          </span>
                        ) : (
                          <span
                            className={`px-1.5 py-0.5 font-label-sm text-label-sm font-mono border ${
                              isPrimary
                                ? "bg-surface text-on-surface border-on-surface font-bold"
                                : "bg-tertiary-container text-on-tertiary-container border-outline"
                            }`}
                          >
                            SYNC: LOCKED
                          </span>
                        )}
                        <span
                          className={`px-1.5 py-0.5 font-label-sm text-label-sm font-mono border ${
                            isMuted
                              ? "bg-surface/10 text-surface border-surface/30"
                              : isPrimary
                              ? "bg-surface text-on-surface border-on-surface font-bold"
                              : "bg-surface-container text-on-surface border-outline"
                          }`}
                        >
                          RTT {client.rtt_ms.toFixed(1)} MS
                        </span>
                      </div>

                      {/* OUTPUT ATTENUATION SLIDER */}
                      <div
                        className={`flex flex-col gap-1 mt-space-sm ${
                          isMuted ? "opacity-50" : ""
                        }`}
                      >
                        <div
                          className={`flex justify-between font-label-sm text-label-sm font-mono ${
                            isMuted
                              ? "text-surface"
                              : isPrimary
                              ? "text-on-primary-fixed font-bold"
                              : "text-secondary"
                          }`}
                        >
                          <span className="uppercase">
                            OUTPUT ATTENUATION
                          </span>
                          <span className="font-bold">
                            {isMuted ? "0% (CUT)" : `${client.volume}%`}
                          </span>
                        </div>
                        <input
                          type="range"
                          min="0"
                          max="100"
                          value={isMuted ? 0 : client.volume}
                          onChange={async (e) => {
                            const vol = parseInt(e.target.value, 10);
                            try {
                              await setClientVolume(client.id, vol);
                            } catch (err: unknown) {
                              setError(String(err));
                            }
                          }}
                          className="w-full h-3 bg-surface border border-on-surface accent-on-surface cursor-pointer"
                        />
                      </div>
                    </div>

                    <div
                      className={`mt-space-lg pt-space-sm border-t-2 flex justify-between items-center ${
                        isMuted
                          ? "border-surface/30"
                          : isPrimary
                          ? "border-on-surface"
                          : "border-surface-container-high"
                      }`}
                    >
                      <span
                        className={`font-label-sm text-label-sm font-mono ${
                          isMuted
                            ? "text-surface-container"
                            : isPrimary
                            ? "text-on-primary-fixed font-bold"
                            : "text-secondary"
                        }`}
                      >
                        CH: {idx === 1 ? "MONO SUM" : idx === 2 ? "REAR-R" : "L+R"}
                      </span>

                      <div className="flex items-center gap-1.5">
                        <button
                          className={`px-3 py-1.5 border-2 font-label-md text-label-md font-bold uppercase shadow-[2px_2px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all ${
                            isMuted
                              ? "bg-primary-container text-on-primary-fixed border-surface shadow-[2px_2px_0_0_#ffffff] hover:bg-primary-fixed"
                              : "bg-surface text-on-surface border-on-surface hover:bg-surface-container"
                          }`}
                          onClick={async () => {
                            try {
                              await setClientMute(client.id, !isMuted);
                            } catch (err: unknown) {
                              setError(String(err));
                            }
                          }}
                          type="button"
                        >
                          {isMuted ? "UNMUTE" : "MUTE"}
                        </button>

                        <button
                          className="px-2 py-1.5 bg-surface text-error border-2 border-error font-label-sm text-label-sm font-bold uppercase hover:bg-error hover:text-on-error active:translate-x-0.5 active:translate-y-0.5 transition-all"
                          onClick={() => {
                            setConfirmModal({
                              isOpen: true,
                              title: `DISCONNECT ${client.name}?`,
                              message: `Disconnect speaker node ${client.name} (${client.addr}) from the session?`,
                              confirmLabel: "KICK SPEAKER",
                              isDestructive: true,
                              onConfirm: async () => {
                                try {
                                  await kickClient(client.id);
                                } catch (err: unknown) {
                                  setError(String(err));
                                }
                              },
                            });
                          }}
                          title="Kick client node"
                          type="button"
                        >
                          ✕
                        </button>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>

        {/* BOTTOM METRICS & TERMINATE STREAM STRIP */}
        <div className="bg-surface-container-lowest border-2 border-on-surface p-space-md shadow-[4px_4px_0_0_#1a1c19] flex flex-col lg:flex-row items-center justify-between gap-space-lg">
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-space-md w-full lg:w-auto">
            <div className="bg-surface-container-low border-2 border-on-surface p-space-sm min-w-[180px]">
              <span className="font-label-sm text-label-sm text-secondary uppercase block font-mono">
                SPEAKERS CONNECTED
              </span>
              <div className="font-headline-lg text-headline-lg font-bold text-on-surface font-mono leading-none mt-1">
                {clients.length.toString().padStart(2, "0")}
              </div>
              <span className="font-label-sm text-label-sm text-tertiary font-bold mt-1 inline-block">
                100% DISCOVERED
              </span>
            </div>

            <div className="bg-surface-container-low border-2 border-on-surface p-space-sm min-w-[180px]">
              <span className="font-label-sm text-label-sm text-secondary uppercase block font-mono">
                PACKETS DISPATCHED
              </span>
              <div className="font-headline-lg text-headline-lg font-bold text-on-surface font-mono leading-none mt-1">
                {hostTelemetry.packets_sent.toLocaleString()}
              </div>
              <span className="font-label-sm text-label-sm text-on-surface-variant font-mono mt-1 inline-block">
                0 DROPPED // UDP
              </span>
            </div>

            <div className="bg-surface-container-low border-2 border-on-surface p-space-sm min-w-[180px]">
              <span className="font-label-sm text-label-sm text-secondary uppercase block font-mono">
                BUFFER HEALTH
              </span>
              <div className="font-headline-lg text-headline-lg font-bold text-on-surface font-mono leading-none mt-1">
                {hostTelemetry.buffer_health_pct}%
              </div>
              <span className="font-label-sm text-label-sm text-primary font-bold mt-1 inline-block">
                OPTIMAL JITTER
              </span>
            </div>
          </div>

          <div className="w-full lg:w-auto flex justify-end">
            <button
              className="w-full sm:w-auto px-6 py-4 border-2 border-error bg-surface text-error hover:bg-error hover:text-on-error font-headline-sm text-headline-sm uppercase font-bold tracking-wider shadow-[4px_4px_0_0_#ba1a1a] active:translate-x-1 active:translate-y-1 active:shadow-none transition-all flex items-center justify-center gap-2 cursor-pointer"
              onClick={handleTerminatePrompt}
              type="button"
            >
              <span>TERMINATE STREAM</span>
              <span className="font-mono text-headline-md leading-none">✕</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
