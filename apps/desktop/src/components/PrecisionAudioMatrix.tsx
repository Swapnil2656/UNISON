import React, { useState } from "react";
import { useAppStore } from "../store/useAppStore";
import {
  setClientDelay,
  setClientChannelMode,
  setClientPhaseInvert,
  setClientBalance,
  setClientSolo,
  setClientMute,
  sendTestTone,
  runCalibration,
  resetMatrix,
} from "../lib/tauri";

export const PrecisionAudioMatrix: React.FC = () => {
  const {
    clients,
    matrixSettings,
    updateClientMatrix,
    setAllMatrixSettings,
    saveMatrixPreset,
    loadMatrixPreset,
    activeMatrixPreset,
    setConfirmModal,
    setError,
  } = useAppStore();

  const [activeSlot, setActiveSlot] = useState<number>(activeMatrixPreset || 1);
  const [calibrating, setCalibrating] = useState<boolean>(false);
  const [calibratedNotice, setCalibratedNotice] = useState<string | null>(null);
  const [testingClient, setTestingClient] = useState<string | null>(null);

  // Fallback sample nodes if running before any clients join
  const displayClients =
    clients.length > 0
      ? clients
      : [
          {
            id: "node-01",
            name: "VISHAL-AIR-M2",
            addr: "192.168.1.15:9875",
            rtt_ms: 1.8,
            volume: 92,
            muted: false,
            channel_mode: "Stereo",
            delay_ms: 0.0,
            phase_inverted: false,
            balance: 0.0,
            solo: false,
            status: "locked",
          },
          {
            id: "node-02",
            name: "STUDIO-DESK-PC",
            addr: "192.168.1.42:9875",
            rtt_ms: 2.1,
            volume: 85,
            muted: false,
            channel_mode: "Mono",
            delay_ms: -1.4,
            phase_inverted: false,
            balance: 0.0,
            solo: false,
            status: "locked",
          },
          {
            id: "node-03",
            name: "LIVING-ROOM-MINI",
            addr: "192.168.1.88:9875",
            rtt_ms: 3.4,
            volume: 0,
            muted: true,
            channel_mode: "Right",
            delay_ms: 2.8,
            phase_inverted: true,
            balance: 50,
            solo: false,
            status: "muted",
          },
        ];

  const handleChannelModeChange = async (
    clientId: string,
    mode: "Stereo" | "Left" | "Right" | "MonoSum"
  ) => {
    updateClientMatrix(clientId, { channel_mode: mode });
    try {
      await setClientChannelMode(clientId, mode);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleDelayChange = async (clientId: string, delayMs: number) => {
    const clamped = Math.round(Math.max(-50, Math.min(50, delayMs)) * 10) / 10;
    updateClientMatrix(clientId, { delay_ms: clamped });
    try {
      await setClientDelay(clientId, clamped);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleBalanceChange = async (clientId: string, balance: number) => {
    const clamped = Math.round(Math.max(-100, Math.min(100, balance)));
    updateClientMatrix(clientId, { balance: clamped });
    try {
      await setClientBalance(clientId, clamped / 100);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleTogglePhase = async (
    clientId: string,
    currentPhase: boolean
  ) => {
    const next = !currentPhase;
    updateClientMatrix(clientId, { phase_invert: next });
    try {
      await setClientPhaseInvert(clientId, next);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleToggleSolo = async (clientId: string, currentSolo: boolean) => {
    const next = !currentSolo;
    updateClientMatrix(clientId, { solo: next });
    try {
      await setClientSolo(clientId, next);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleToggleMute = async (clientId: string, currentMuted: boolean) => {
    const next = !currentMuted;
    updateClientMatrix(clientId, { mute: next });
    try {
      await setClientMute(clientId, next);
    } catch (err: unknown) {
      setError(String(err));
    }
  };

  const handleTestTone = async (clientId: string) => {
    setTestingClient(clientId);
    try {
      await sendTestTone(clientId);
    } catch (err: unknown) {
      setError(String(err));
    } finally {
      setTimeout(() => setTestingClient(null), 1000);
    }
  };

  const handleAutoAlign = async () => {
    setCalibrating(true);
    setCalibratedNotice(null);
    try {
      const res = await runCalibration();
      setCalibratedNotice(
        `AUTO-ALIGN COMPLETE: Compensated ${res.measured_delays.length} nodes.`
      );
      for (const sp of res.measured_delays) {
        updateClientMatrix(sp.id, { delay_ms: sp.delay_ms });
      }
    } catch (err: unknown) {
      setError(String(err));
    } finally {
      setCalibrating(false);
      setTimeout(() => setCalibratedNotice(null), 4000);
    }
  };

  const handleSavePreset = (slot: number) => {
    saveMatrixPreset(slot);
    setCalibratedNotice(`PRESET ${slot} STORED`);
    setTimeout(() => setCalibratedNotice(null), 2500);
  };

  const handleLoadPreset = (slot: number) => {
    setActiveSlot(slot);
    loadMatrixPreset(slot);
    setCalibratedNotice(`PRESET ${slot} RECALLED`);
    setTimeout(() => setCalibratedNotice(null), 2500);
  };

  const handleResetMatrixPrompt = () => {
    setConfirmModal({
      isOpen: true,
      title: "RESET DSP MATRIX TO ZERO?",
      message:
        "This will reset all delay trims, channel routings, balance pans, phase inversions, and solos for all speaker nodes to factory defaults.",
      confirmLabel: "RESET MATRIX",
      isDestructive: true,
      onConfirm: async () => {
        try {
          await resetMatrix();
          setAllMatrixSettings({});
          setCalibratedNotice("MATRIX RESET TO DEFAULTS");
          setTimeout(() => setCalibratedNotice(null), 2500);
        } catch (err: unknown) {
          setError(String(err));
        }
      },
    });
  };

  return (
    <div className="flex flex-col w-full">
      {/* HEADER HERO */}
      <div className="w-full bg-on-surface text-surface px-space-lg py-space-lg border-b-2 border-on-surface shadow-[0_4px_0_0_#1a1c19]">
        <div className="flex flex-wrap items-center justify-between gap-space-sm mb-space-sm">
          <div className="flex items-center gap-space-sm">
            <span className="inline-flex items-center gap-1.5 px-2 py-0.5 bg-primary-container text-on-primary-fixed font-label-md text-label-md uppercase tracking-wider font-bold">
              <span className="w-2 h-2 rounded-full bg-on-surface inline-block animate-neo-pulse" />
              DSP ROUTING MATRIX
            </span>
            <span className="font-label-md text-label-md tracking-widest text-primary-container bg-surface-container/10 px-2 py-0.5 border border-primary-container/40">
              CH 1-8 // MULTI-POINT ACOUSTIC ALIGNMENT
            </span>
          </div>
          <div className="font-label-sm text-label-sm text-surface-container-high tracking-wider uppercase font-mono">
            32-BIT FLOAT DSP // SUB-SAMPLE OFFSET // PHASE CORRECTION
          </div>
        </div>

        <div className="flex items-baseline justify-between flex-wrap gap-space-md">
          <h1 className="font-headline-xl text-headline-xl uppercase text-surface tracking-tight font-extrabold m-0">
            PRECISION AUDIO MATRIX
          </h1>
          <div className="flex items-center gap-space-sm">
            <span className="font-label-sm text-label-sm text-surface-variant uppercase">
              ACTIVE NODES
            </span>
            <span className="font-label-lg text-label-lg font-mono text-primary-container bg-on-surface px-2 py-1 border border-outline">
              {displayClients.length.toString().padStart(2, "0")} CLUSTER NODES
            </span>
          </div>
        </div>
      </div>

      <div className="p-space-lg flex flex-col gap-space-lg">
        {/* TOP TOOLBAR: PRESET SLOTS, CALIBRATE, RESET */}
        <div className="bg-surface-container-lowest border-2 border-on-surface p-space-md shadow-[4px_4px_0_0_#1a1c19] flex flex-wrap items-center justify-between gap-space-md">
          {/* PRESET SLOTS */}
          <div className="flex items-center gap-2 flex-wrap">
            <span className="font-label-sm text-label-sm font-bold uppercase tracking-wider text-on-surface font-mono">
              PRESET:
            </span>
            {[1, 2, 3, 4].map((slot) => (
              <button
                key={slot}
                type="button"
                onClick={() => handleLoadPreset(slot)}
                className={`px-3 py-1.5 font-label-md text-label-md uppercase font-bold border-2 border-on-surface shadow-[2px_2px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all cursor-pointer ${
                  activeSlot === slot
                    ? "bg-primary-container text-on-primary-fixed"
                    : "bg-surface text-on-surface hover:bg-surface-container-high"
                }`}
              >
                SLOT {slot}
              </button>
            ))}

            <button
              type="button"
              onClick={() => handleSavePreset(activeSlot)}
              className="px-3 py-1.5 bg-surface text-on-surface border-2 border-on-surface font-label-md text-label-md uppercase font-bold shadow-[2px_2px_0_0_#1a1c19] hover:bg-surface-container-high active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all cursor-pointer"
            >
              [ SAVE PRESET ]
            </button>
          </div>

          {/* ACTION BUTTONS */}
          <div className="flex items-center gap-space-sm flex-wrap">
            {calibratedNotice && (
              <span className="font-label-sm text-label-sm text-tertiary font-bold bg-tertiary-container px-2 py-1 border border-outline font-mono">
                {calibratedNotice}
              </span>
            )}

            <button
              type="button"
              disabled={calibrating}
              onClick={handleAutoAlign}
              className="px-4 py-2 bg-primary-container text-on-primary-fixed border-2 border-on-surface font-label-md text-label-md uppercase font-bold tracking-wider shadow-[3px_3px_0_0_#1a1c19] hover:bg-primary-fixed active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all flex items-center gap-1.5 cursor-pointer disabled:opacity-50"
            >
              <span className="material-symbols-outlined text-[16px]">
                {calibrating ? "hourglass_empty" : "bolt"}
              </span>
              <span>
                {calibrating ? "CALIBRATING CLUSTER..." : "AUTO-ALIGN ACOUSTIC LATENCY"}
              </span>
            </button>

            <button
              type="button"
              onClick={handleResetMatrixPrompt}
              className="px-3 py-2 bg-surface text-error border-2 border-error font-label-md text-label-md uppercase font-bold tracking-wider shadow-[3px_3px_0_0_#ba1a1a] hover:bg-error hover:text-on-error active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all flex items-center gap-1 cursor-pointer"
            >
              <span className="material-symbols-outlined text-[16px]">
                restart_alt
              </span>
              <span>RESET</span>
            </button>
          </div>
        </div>

        {/* MATRIX CHANNEL STRIPS */}
        <div className="flex flex-col gap-space-md">
          {displayClients.map((client, idx) => {
            const settings = matrixSettings[client.id] || {
              delay_ms: client.delay_ms || 0.0,
              channel_mode: (client.channel_mode as "Stereo" | "Left" | "Right" | "MonoSum") || "Stereo",
              phase_invert: client.phase_inverted || false,
              balance: client.balance || 0,
              solo: client.solo || false,
              mute: client.muted,
            };

            const distanceMeters = (
              Math.abs(settings.delay_ms) * 0.343
            ).toFixed(2);
            const isTesting = testingClient === client.id;

            return (
              <div
                key={client.id}
                className={`border-2 border-on-surface p-space-md shadow-[4px_4px_0_0_#1a1c19] flex flex-col gap-space-md transition-all ${
                  settings.solo
                    ? "bg-primary-container text-on-primary-fixed"
                    : settings.mute
                    ? "bg-surface-container opacity-60 text-on-surface"
                    : "bg-surface-container-lowest text-on-surface"
                }`}
              >
                {/* STRIP TOP BAR: NODE META & QUICK ACTIONS */}
                <div className="flex flex-wrap items-center justify-between border-b-2 border-on-surface pb-space-xs gap-space-sm">
                  <div className="flex items-center gap-space-sm flex-wrap">
                    <span className="font-label-sm text-label-sm bg-on-surface text-surface px-2 py-0.5 font-mono font-bold">
                      STRIP #{(idx + 1).toString().padStart(2, "0")}
                    </span>
                    <h3 className="font-headline-sm text-headline-sm uppercase font-bold tracking-tight m-0">
                      {client.name}
                    </h3>
                    <span className="font-label-sm text-label-sm font-mono text-on-surface-variant">
                      ({client.addr})
                    </span>
                    <span className="px-1.5 py-0.5 bg-surface text-on-surface border border-on-surface font-label-sm text-label-sm font-mono font-bold">
                      RTT {client.rtt_ms.toFixed(1)} MS
                    </span>
                  </div>

                  <div className="flex items-center gap-space-xs">
                    {/* TEST TONE IDENTIFY SPEAKER */}
                    <button
                      type="button"
                      onClick={() => handleTestTone(client.id)}
                      className={`px-3 py-1 font-label-sm text-label-sm uppercase font-bold border border-on-surface shadow-[2px_2px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all flex items-center gap-1 cursor-pointer ${
                        isTesting
                          ? "bg-error text-on-error"
                          : "bg-surface text-on-surface hover:bg-surface-container-high"
                      }`}
                      title="Play 440 Hz test tone on this speaker only"
                    >
                      <span className="material-symbols-outlined text-[14px]">
                        volume_up
                      </span>
                      <span>{isTesting ? "PLAYING..." : "TEST TONE"}</span>
                    </button>

                    {/* PHASE INVERT */}
                    <button
                      type="button"
                      onClick={() =>
                        handleTogglePhase(client.id, settings.phase_invert)
                      }
                      className={`px-3 py-1 font-label-sm text-label-sm uppercase font-bold border border-on-surface shadow-[2px_2px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all cursor-pointer ${
                        settings.phase_invert
                          ? "bg-error text-on-error"
                          : "bg-surface text-on-surface hover:bg-surface-container-high"
                      }`}
                      title="Invert audio phase 180 degrees"
                    >
                      Ø 180° {settings.phase_invert ? "INV" : "NORM"}
                    </button>

                    {/* SOLO */}
                    <button
                      type="button"
                      onClick={() =>
                        handleToggleSolo(client.id, settings.solo)
                      }
                      className={`px-3 py-1 font-label-sm text-label-sm uppercase font-bold border border-on-surface shadow-[2px_2px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all cursor-pointer ${
                        settings.solo
                          ? "bg-on-surface text-surface"
                          : "bg-surface text-on-surface hover:bg-surface-container-high"
                      }`}
                    >
                      SOLO
                    </button>

                    {/* MUTE */}
                    <button
                      type="button"
                      onClick={() =>
                        handleToggleMute(client.id, settings.mute)
                      }
                      className={`px-3 py-1 font-label-sm text-label-sm uppercase font-bold border border-on-surface shadow-[2px_2px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all cursor-pointer ${
                        settings.mute
                          ? "bg-error text-on-error"
                          : "bg-surface text-on-surface hover:bg-surface-container-high"
                      }`}
                    >
                      MUTE
                    </button>
                  </div>
                </div>

                {/* CONTROLS GRID */}
                <div className="grid grid-cols-1 lg:grid-cols-12 gap-space-lg items-center">
                  {/* CHANNEL ROUTING MODE */}
                  <div className="lg:col-span-4 flex flex-col gap-1.5">
                    <span className="font-label-sm text-label-sm uppercase font-bold tracking-wider font-mono">
                      CHANNEL ROUTING ASSIGNMENT
                    </span>
                    <div className="grid grid-cols-4 gap-1">
                      {(
                        [
                          { key: "Stereo", label: "STEREO" },
                          { key: "Left", label: "LEFT" },
                          { key: "Right", label: "RIGHT" },
                          { key: "MonoSum", label: "MONO SUM" },
                        ] as const
                      ).map(({ key, label }) => (
                        <button
                          key={key}
                          type="button"
                          onClick={() =>
                            handleChannelModeChange(client.id, key)
                          }
                          className={`py-1.5 text-center font-label-sm text-label-sm font-bold border border-on-surface uppercase shadow-[1px_1px_0_0_#1a1c19] active:translate-x-0.5 active:translate-y-0.5 active:shadow-none transition-all cursor-pointer ${
                            settings.channel_mode === key
                              ? "bg-on-surface text-surface"
                              : "bg-surface text-on-surface hover:bg-surface-container-high"
                          }`}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  </div>

                  {/* ACOUSTIC LATENCY DELAY TRIM (-50ms to +50ms) */}
                  <div className="lg:col-span-5 flex flex-col gap-1.5 bg-surface-container-low p-space-sm border border-on-surface">
                    <div className="flex justify-between items-baseline font-label-sm text-label-sm">
                      <span className="font-bold uppercase font-mono">
                        ACOUSTIC DELAY TRIM
                      </span>
                      <div className="font-mono text-on-surface">
                        <span className="font-bold bg-on-surface text-surface px-1.5 py-0.2">
                          {settings.delay_ms >= 0 ? "+" : ""}
                          {settings.delay_ms.toFixed(1)} MS
                        </span>{" "}
                        <span className="text-secondary text-[10px]">
                          (≈ {distanceMeters} m)
                        </span>
                      </div>
                    </div>

                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() =>
                          handleDelayChange(
                            client.id,
                            settings.delay_ms - 0.5
                          )
                        }
                        className="px-2 py-0.5 bg-surface text-on-surface border border-on-surface font-label-sm text-label-sm font-bold hover:bg-surface-container-high cursor-pointer"
                      >
                        -0.5
                      </button>

                      <input
                        type="range"
                        min="-50"
                        max="50"
                        step="0.1"
                        value={settings.delay_ms}
                        onChange={(e) =>
                          handleDelayChange(
                            client.id,
                            parseFloat(e.target.value)
                          )
                        }
                        className="flex-1 h-3 bg-surface border border-on-surface accent-on-surface cursor-pointer"
                      />

                      <button
                        type="button"
                        onClick={() =>
                          handleDelayChange(
                            client.id,
                            settings.delay_ms + 0.5
                          )
                        }
                        className="px-2 py-0.5 bg-surface text-on-surface border border-on-surface font-label-sm text-label-sm font-bold hover:bg-surface-container-high cursor-pointer"
                      >
                        +0.5
                      </button>

                      <button
                        type="button"
                        onClick={() => handleDelayChange(client.id, 0)}
                        className="px-1.5 py-0.5 bg-surface text-on-surface border border-on-surface font-label-sm text-[9px] font-bold hover:bg-surface-container-high cursor-pointer uppercase font-mono"
                        title="Reset delay to 0.0 ms"
                      >
                        ZERO
                      </button>
                    </div>

                    <div className="flex justify-between font-label-sm text-label-sm text-secondary font-mono text-[9px]">
                      <span>-50.0 MS</span>
                      <span>-25.0</span>
                      <span className="text-on-surface font-bold">0.0 MS</span>
                      <span>+25.0</span>
                      <span>+50.0 MS</span>
                    </div>
                  </div>

                  {/* STEREO BALANCE PAN (-100 to +100) */}
                  <div className="lg:col-span-3 flex flex-col gap-1.5 bg-surface-container-low p-space-sm border border-on-surface">
                    <div className="flex justify-between items-baseline font-label-sm text-label-sm">
                      <span className="font-bold uppercase font-mono">
                        STEREO PAN
                      </span>
                      <span className="font-mono text-on-surface font-bold">
                        {settings.balance === 0
                          ? "CENTER"
                          : settings.balance < 0
                          ? `${Math.abs(settings.balance)}% L`
                          : `${settings.balance}% R`}
                      </span>
                    </div>

                    <div className="flex items-center gap-1.5">
                      <input
                        type="range"
                        min="-100"
                        max="100"
                        value={settings.balance}
                        onChange={(e) =>
                          handleBalanceChange(
                            client.id,
                            parseInt(e.target.value, 10)
                          )
                        }
                        className="flex-1 h-3 bg-surface border border-on-surface accent-on-surface cursor-pointer"
                      />

                      <button
                        type="button"
                        onClick={() => handleBalanceChange(client.id, 0)}
                        className="px-1.5 py-0.5 bg-surface text-on-surface border border-on-surface font-label-sm text-[9px] font-bold hover:bg-surface-container-high cursor-pointer uppercase font-mono"
                        title="Center balance"
                      >
                        CTR
                      </button>
                    </div>

                    <div className="flex justify-between font-label-sm text-label-sm text-secondary font-mono text-[9px]">
                      <span>100% L</span>
                      <span className="text-on-surface font-bold">CTR</span>
                      <span>100% R</span>
                    </div>
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
};
