import React, { useEffect, useRef, useState } from "react";
import {
  Activity,
  Disc3,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from "lucide-react";
import type { EqSettings } from "../lib/api";
import { getAlignedAudioLevels } from "../lib/audioLevels";
import { ytControl } from "../lib/ytController";
import { dbLabel, formatTime, pickActiveMusicApp, useAppStore } from "../store/useAppStore";

const EQ_PRESETS: { label: string; eq: EqSettings }[] = [
  { label: "FLAT", eq: { low_db: 0, mid_db: 0, high_db: 0, limiter_enabled: false } },
  { label: "BASS", eq: { low_db: 6.0, mid_db: -0.5, high_db: 1.5, limiter_enabled: true } },
  { label: "CLUB", eq: { low_db: 4.5, mid_db: -1.5, high_db: 4.5, limiter_enabled: true } },
  { label: "VOCAL", eq: { low_db: -2.0, mid_db: 4.0, high_db: 2.0, limiter_enabled: false } },
];

interface VerticalFaderProps {
  label: string;
  sub: string;
  valueLabel: string;
  value: number;
  min: number;
  max: number;
  step: number;
  color: string;
  bipolar?: boolean;
  onChange: (val: number) => void;
  onCommit?: (val: number) => void;
  onReset?: () => void;
}

const VerticalFader: React.FC<VerticalFaderProps> = ({
  label,
  sub,
  valueLabel,
  value,
  min,
  max,
  step,
  color,
  bipolar = false,
  onChange,
  onCommit,
  onReset,
}) => {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const [dragging, setDragging] = useState(false);
  const ratio = Math.max(0, Math.min(1, (value - min) / (max - min)));

  const computeVal = (clientY: number) => {
    const el = trackRef.current;
    if (!el) return value;
    const rect = el.getBoundingClientRect();
    if (rect.height <= 0) return value;
    const r = 1 - Math.max(0, Math.min(1, (clientY - rect.top) / rect.height));
    const snapped = Math.round((min + r * (max - min)) / step) * step;
    return Math.max(min, Math.min(max, Number(snapped.toFixed(2))));
  };

  const fillBottom = bipolar ? `${Math.min(50, ratio * 100)}%` : "0%";
  const fillHeight = bipolar ? `${Math.abs(ratio - 0.5) * 100}%` : `${ratio * 100}%`;

  return (
    <div className="flex flex-col items-center justify-between gap-2 p-3 select-none">
      <div className="font-mono text-[10.5px] font-bold text-white tabular">{valueLabel}</div>

      <div
        ref={trackRef}
        role="slider"
        tabIndex={0}
        aria-label={label}
        aria-valuemin={min}
        aria-valuemax={max}
        aria-valuenow={value}
        aria-orientation="vertical"
        onDoubleClick={() => onReset?.()}
        onPointerDown={(e) => {
          e.currentTarget.setPointerCapture(e.pointerId);
          setDragging(true);
          onChange(computeVal(e.clientY));
        }}
        onPointerMove={(e) => {
          if (dragging && e.buttons === 1) onChange(computeVal(e.clientY));
        }}
        onPointerUp={(e) => {
          if (dragging) {
            setDragging(false);
            const v = computeVal(e.clientY);
            onChange(v);
            onCommit?.(v);
          }
        }}
        onPointerCancel={() => setDragging(false)}
        className="relative w-12 h-[170px] flex items-center justify-center cursor-ns-resize touch-none"
      >
        <div className="pointer-events-none absolute inset-y-2 left-1 right-1 flex flex-col justify-between opacity-30">
          {[0, 1, 2, 3, 4, 5, 6].map((idx) => (
            <div key={idx} className="flex items-center justify-between">
              <span className={`${idx === 3 ? "w-2.5 bg-white" : "w-1.5 bg-[#666666]"} h-[1px]`} />
              <span className={`${idx === 3 ? "w-2.5 bg-white" : "w-1.5 bg-[#666666]"} h-[1px]`} />
            </div>
          ))}
        </div>

        <div className="relative w-2 h-full bg-[#141414] border border-[#303030]">
          <div
            className="absolute left-0 right-0"
            style={{ bottom: fillBottom, height: fillHeight, background: color }}
          />
        </div>

        <div
          className="pointer-events-none absolute left-1/2 -translate-x-1/2 translate-y-1/2 w-9 h-4 bg-white border border-black"
          style={{ bottom: `${ratio * 100}%` }}
        >
          <span className="block w-full h-[2px] mt-[6px]" style={{ background: color }} />
        </div>
      </div>

      <div className="text-center leading-tight">
        <div className="font-mono text-[10.5px] font-bold uppercase text-white">{label}</div>
        <div className="font-mono text-[9px] text-white/40 uppercase">{sub}</div>
      </div>
    </div>
  );
};

const FREQ_LABELS: Array<{ pos: number; text: string }> = [
  { pos: 0, text: "30" },
  { pos: 5, text: "80" },
  { pos: 8, text: "150" },
  { pos: 14, text: "500" },
  { pos: 18, text: "1k" },
  { pos: 23, text: "3k" },
  { pos: 27, text: "6.5k" },
  { pos: 31, text: "16k" },
];

/**
 * True 32-band logarithmic FFT Spectrum Analyzer (30 Hz..18 kHz, -60..0 dBFS).
 * Driven exclusively by real post-EQ FFT bins from Rust (`hostTelemetry.spectrum`)—
 * never fakes bars when not hosting.
 */
export const SpectrumAnalyzer: React.FC = () => {
  const { status, hostTelemetry, localMonitor, toggleLocalMonitor, busy } = useAppStore();
  const checkingLocal = busy === "local_monitor";
  const isHost = Boolean(status?.host);
  const dspLive = isHost || localMonitor;
  const spectrum = dspLive ? hostTelemetry?.spectrum ?? [] : [];
  const hasSignal = spectrum.some((v) => v > 0.015);

  const specRef = useRef<HTMLCanvasElement | null>(null);
  const stRef = useRef({ spectrum, dspLive });
  stRef.current = { spectrum, dspLive };

  useEffect(() => {
    const canvas = specRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const BANDS = 32;
    const smooth = new Float32Array(BANDS);
    const peaks = new Float32Array(BANDS);
    let last = performance.now();
    let raf = 0;

    const resize = () => {
      const r = canvas.getBoundingClientRect();
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      canvas.width = Math.max(1, Math.floor(r.width * dpr));
      canvas.height = Math.max(1, Math.floor(r.height * dpr));
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(canvas);

    const draw = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - last) / 1000));
      last = now;
      const st = stRef.current;
      const w = canvas.clientWidth;
      const h = canvas.clientHeight;
      ctx.clearRect(0, 0, w, h);

      const padL = 32;
      const padB = 18;
      const plotW = Math.max(1, w - padL - 6);
      const plotH = Math.max(1, h - padB - 6);
      const top = 4;

      // dB horizontal reference gridlines
      ctx.font = "9px ui-monospace, 'SF Mono', Menlo, monospace";
      ctx.textAlign = "right";
      ctx.textBaseline = "middle";
      const dbs = [0, -15, -30, -45, -60];
      for (const db of dbs) {
        const y = top + ((0 - db) / 60) * plotH;
        ctx.strokeStyle = db === 0 ? "#333333" : "#1c1c1c";
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(padL, Math.round(y) + 0.5);
        ctx.lineTo(padL + plotW, Math.round(y) + 0.5);
        ctx.stroke();
        ctx.fillStyle = "#666666";
        ctx.fillText(db === 0 ? "0dB" : `${db}`, padL - 5, y);
      }

      const gap = 3;
      const bw = Math.max(2, (plotW - gap * (BANDS - 1)) / BANDS);
      const attack = 1 - Math.exp(-dt * 26);
      const release = 1 - Math.exp(-dt * 8);

      // Draw true 60 fps latency-aligned FFT magnitude bars + peak-hold caps
      // (works automatically via Unison's default passive system tap, AND post-EQ
      // when Hosting or Local EQ & FFT is enabled).
      const live = getAlignedAudioLevels(now);
      const spec = live && live.spectrum.length === BANDS ? live.spectrum : st.dspLive ? st.spectrum : [];
      for (let i = 0; i < BANDS; i++) {
        const target = spec.length === BANDS ? Math.max(0, Math.min(1, spec[i])) : 0;
        smooth[i] += (target - smooth[i]) * (target > smooth[i] ? attack : release);
        peaks[i] = Math.max(smooth[i], peaks[i] - dt * 0.28);

        const x = padL + i * (bw + gap);
        const bh = smooth[i] * plotH;
        if (bh >= 1) {
          const barColor =
            i < 10
              ? "#ff2d55" // Sub / Bass (30–180 Hz)
              : i < 22
                ? "#ff9f0a" // Mid (200 Hz–2.5 kHz)
                : "#22e58b"; // High / Air (2.5–18 kHz)
          const r = Math.min(bw * 0.5, bh);
          ctx.fillStyle = barColor;
          ctx.beginPath();
          ctx.roundRect(x, top + plotH - bh, bw, bh, [r, r, 0, 0]);
          ctx.fill();
        }

        const ph = peaks[i] * plotH;
        if (ph >= 1.5) {
          ctx.fillStyle = "#ffffff";
          ctx.beginPath();
          ctx.roundRect(x, top + plotH - ph - 2, bw, 1.5, 0.75);
          ctx.fill();
        }
      }

      // Hz frequency axis labels (marking exact EQ bands 150 Hz / 1 kHz / 6.5 kHz)
      ctx.textAlign = "center";
      ctx.textBaseline = "top";
      for (const lbl of FREQ_LABELS) {
        const x = padL + lbl.pos * (bw + gap) + bw / 2;
        const isEqBand = lbl.text === "150" || lbl.text === "1k" || lbl.text === "6.5k";
        ctx.fillStyle = isEqBand ? "#22e58b" : "#777777";
        ctx.fillText(lbl.text, x, top + plotH + 4);
      }

      raf = requestAnimationFrame(draw);
    };
    raf = requestAnimationFrame(draw);
    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
    };
  }, []);

  return (
    <section className="border-t border-[#262626] px-5 py-3 flex flex-col gap-2 bg-transparent">
      <div className="flex items-center justify-between font-mono text-[10px] uppercase tracking-[0.14em] text-white/45">
        <span className="flex items-center gap-2">
          <Activity className="w-3.5 h-3.5 text-[#22e58b]" />
          FFT Spectrum Analyzer · 1024-pt · 32 Bands (Post-EQ)
        </span>
        <div className="flex items-center gap-3">
          {!isHost && (
            <button
              type="button"
              disabled={checkingLocal}
              onClick={toggleLocalMonitor}
              className={`px-2.5 py-0.5 font-mono text-[9.5px] font-bold uppercase tracking-wider border transition-colors disabled:opacity-60 ${
                localMonitor
                  ? "bg-[#22e58b] text-black border-[#22e58b]"
                  : "bg-black/40 text-[#22e58b] border-[#22e58b] hover:bg-[#22e58b] hover:text-black"
              }`}
              title="Tap this Mac's audio locally for real EQ & FFT without hosting a room"
            >
              {checkingLocal
                ? "CHECKING AUDIO…"
                : localMonitor
                  ? "LOCAL EQ & FFT ON · STOP"
                  : "ENABLE LOCAL EQ & FFT"}
            </button>
          )}
          <span className={dspLive && hasSignal ? "text-[#22e58b]" : "text-white/40"}>
            {dspLive
              ? hasSignal
                ? isHost
                  ? "LIVE FFT // HOST AUDIO"
                  : "LIVE FFT // LOCAL MONITOR"
                : "SILENCE // NOISE FLOOR"
              : "OFFLINE"}
          </span>
        </div>
      </div>
      <canvas ref={specRef} className="w-full h-[132px] block" aria-label="Real-time FFT spectrum analyzer" />
    </section>
  );
};

/**
 * Sound Console — Sharp Wireframe Deck + Vertical EQ Mixer.
 */
export const DjModeView: React.FC<{ embedded?: boolean; hideSpectrum?: boolean }> = ({
  embedded = false,
  hideSpectrum = false,
}) => {
  const {
    status,
    hostTelemetry,
    queue,
    musicApps,
    eqSettings,
    localMonitor,
    toggleLocalMonitor,
    busy,
    systemVolume,
    systemMuted,
    setEqSettings,
    refreshSystemVolume,
    setSystemVolume,
    setSystemMuted,
    togglePlay,
    seek,
    queueNext,
    queuePrev,
    queueJump,
    remoteControl,
    controlMusicApp,
    seekMusicApp,
    setGain,
    setLocalVolume,
    setLocalMute,
    ytPlayer,
    hostNowPlaying,
  } = useAppStore();

  const host = status?.host;
  const client = status?.client;
  const hasTransport = Boolean(host?.transport);
  const isClientSession = Boolean(client);
  const usingRemoteNp = !hasTransport && isClientSession;
  const currentQueue = queue.items.find((i) => i.id === queue.current_id) ?? null;
  const activeApp = pickActiveMusicApp(musicApps, currentQueue?.source);
  const usingHostFallbackNp =
    !hasTransport &&
    !isClientSession &&
    Boolean(host) &&
    !ytPlayer.active &&
    !activeApp?.playing &&
    Boolean(hostNowPlaying?.title) &&
    Boolean(hostNowPlaying?.playing);
  const usingNp = usingRemoteNp || usingHostFallbackNp;
  const usingYt = !hasTransport && !usingNp && ytPlayer.active;
  const isPlaying = hasTransport
    ? Boolean(host?.transport?.playing)
    : usingRemoteNp
      ? hostNowPlaying?.title
        ? Boolean(hostNowPlaying.playing)
        : false
      : usingHostFallbackNp
        ? Boolean(hostNowPlaying?.playing)
        : usingYt
          ? ytPlayer.playing
          : Boolean(activeApp?.playing);

  const trackTitle = hasTransport
    ? host?.transport?.file_name ?? currentQueue?.title ?? "Live Mix"
    : usingNp
      ? hostNowPlaying?.title || "Live Audio"
      : usingYt
        ? ytPlayer.title || currentQueue?.title || "YouTube Music"
        : activeApp?.title ?? currentQueue?.title ?? "No Track";
  const trackSub = hasTransport
    ? "LIVE BROADCAST"
    : usingNp
      ? [
          hostNowPlaying?.artist || (usingRemoteNp ? client?.host_name : null),
          hostNowPlaying?.source?.replace(/_/g, " ").toUpperCase() || "HOST STREAM",
        ]
          .filter(Boolean)
          .join(" // ")
      : usingYt
        ? "YOUTUBE MUSIC // IN-APP"
        : activeApp
          ? [activeApp.artist, activeApp.app_name === "Music" ? "APPLE MUSIC" : activeApp.app_name.toUpperCase()]
              .filter(Boolean)
              .join(" // ")
          : "PRESS PLAY IN SPOTIFY OR MUSIC";
  const artworkUrl = usingNp
    ? hostNowPlaying?.artwork_url ?? null
    : usingYt
      ? ytPlayer.videoId
        ? `https://i.ytimg.com/vi/${ytPlayer.videoId}/hqdefault.jpg`
        : null
      : !hasTransport
        ? activeApp?.artwork_url ?? null
        : null;

  const posMs = hasTransport
    ? hostTelemetry?.position_ms ?? host?.transport?.position_ms ?? 0
    : usingNp
      ? hostNowPlaying?.position_ms ?? 0
      : usingYt
        ? ytPlayer.positionMs
        : activeApp?.position_ms ?? 0;
  const durMs = hasTransport
    ? hostTelemetry?.duration_ms ?? host?.transport?.duration_ms ?? 0
    : usingNp
      ? hostNowPlaying?.duration_ms ?? 0
      : usingYt
        ? ytPlayer.durationMs
        : activeApp?.duration_ms ?? 0;

  const syncRef = useRef({ pos: posMs, at: performance.now() });
  const [elapsedMs, setElapsedMs] = useState(posMs);
  useEffect(() => {
    syncRef.current = { pos: posMs, at: performance.now() };
    setElapsedMs(posMs);
  }, [posMs, activeApp?.title, isPlaying]);

  useEffect(() => {
    if (!isPlaying) return;
    const id = setInterval(() => {
      const next = syncRef.current.pos + (performance.now() - syncRef.current.at);
      setElapsedMs(durMs > 0 ? Math.min(durMs, next) : next);
    }, 250);
    return () => clearInterval(id);
  }, [isPlaying, durMs]);

  useEffect(() => {
    refreshSystemVolume();
  }, [refreshSystemVolume]);

  const [gainLocal, setGainLocal] = useState(host?.gain_db ?? 0);
  const [clientVolLocal, setClientVolLocal] = useState(Math.round((client?.local_volume ?? 1) * 100));
  const [sysVolLocal, setSysVolLocal] = useState(systemVolume);
  useEffect(() => {
    if (host) setGainLocal(host.gain_db);
  }, [host?.gain_db]);
  useEffect(() => {
    if (client) setClientVolLocal(Math.round(client.local_volume * 100));
  }, [client?.local_volume]);
  useEffect(() => {
    setSysVolLocal(systemVolume);
  }, [systemVolume]);

  const progressPct = durMs > 0 ? Math.max(0, Math.min(100, (elapsedMs / durMs) * 100)) : 0;
  const canPlay =
    hasTransport ||
    usingRemoteNp ||
    isClientSession ||
    usingYt ||
    (!usingHostFallbackNp && (Boolean(activeApp) || Boolean(currentQueue)));
  const canSkip = isClientSession || queue.items.length > 0 || (!usingHostFallbackNp && (Boolean(activeApp) || usingYt));
  const canSeek =
    durMs > 0 && (hasTransport || usingRemoteNp || usingYt || (!usingHostFallbackNp && Boolean(activeApp)));

  const seekTo = (e: React.PointerEvent<HTMLDivElement>) => {
    if (!canSeek) return;
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0) return;
    const ratio = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    const target = Math.round(ratio * durMs);
    syncRef.current = { pos: target, at: performance.now() };
    setElapsedMs(target);
    if (hasTransport) seek(target);
    else if (usingRemoteNp) remoteControl({ action: "seek", position_ms: target });
    else if (usingYt) ytControl.seekMs(target);
    else if (activeApp) seekMusicApp(activeApp.app_name, target);
  };

  return (
    <div className="w-full flex-1 flex flex-col bg-transparent">
      {/* Row 1: Header Grid Strip */}
      <div className={`border-b border-[#262626] flex items-stretch divide-x divide-[#262626] ${embedded ? "" : "pt-7"}`}>
        <div className="flex-1 px-5 py-3 flex items-center justify-between gap-3">
          <div>
            <div className="font-mono text-[9.5px] uppercase tracking-[0.16em] text-white/45">
              Audio // Live
            </div>
            <h1 className="text-[22px] font-bold uppercase tracking-tight text-white">Sound Deck</h1>
          </div>
          <span className="font-mono text-[10.5px] font-semibold uppercase tracking-[0.1em] text-[#22e58b]">
            {host ? "LIVE DSP" : localMonitor ? "LIVE LOCAL EQ & FFT" : "SAVED // ENABLE LIVE EQ OR HOST"}
          </span>
        </div>
      </div>

      {/* Row 2: Clean 2-Column Sharp Architectural Console (Deck A + Vertical EQ Mixer) */}
      <div className="flex-1 grid grid-cols-1 lg:grid-cols-12 divide-y lg:divide-y-0 lg:divide-x divide-[#262626]">
        {/* DECK A */}
        <section className="lg:col-span-5 p-5 flex flex-col justify-between gap-4">
          <div className="flex items-center justify-between border-b border-[#262626] pb-2 font-mono text-[10px] uppercase tracking-[0.14em] text-white/50">
            <span>DECK A</span>
            <span className="text-white tabular">
              {formatTime(elapsedMs)} / {durMs > 0 ? formatTime(durMs) : "--:--"}
            </span>
          </div>

          <div className="flex items-center gap-4">
            <div className="w-28 h-28 border border-[#333333] bg-[#0a0a0a] overflow-hidden shrink-0 flex items-center justify-center">
              {artworkUrl ? (
                <img src={artworkUrl} alt={trackTitle} className="w-full h-full object-cover" />
              ) : (
                <Disc3 className={`w-10 h-10 text-white/35 ${isPlaying ? "animate-dj-spin" : ""}`} />
              )}
            </div>
            <div className="min-w-0">
              <div className="text-[18px] font-bold text-white truncate">{trackTitle}</div>
              <div className="font-mono text-[10px] text-white/50 truncate mt-1">{trackSub}</div>
              <div className="mt-2 inline-block px-2 py-0.5 border border-[#333333] font-mono text-[9.5px] uppercase text-[#22e58b]">
                {isPlaying ? "PLAYING" : "PAUSED"}
              </div>
            </div>
          </div>

          <div
            role={canSeek ? "slider" : "progressbar"}
            onPointerDown={(e) => {
              if (!canSeek) return;
              e.currentTarget.setPointerCapture(e.pointerId);
              seekTo(e);
            }}
            onPointerMove={(e) => {
              if (canSeek && e.buttons === 1) seekTo(e);
            }}
            className={`h-4 flex items-center ${canSeek ? "cursor-pointer touch-none" : ""}`}
          >
            <div className="w-full h-1.5 bg-[#262626]">
              <div className="h-full bg-[#22e58b]" style={{ width: `${progressPct}%` }} />
            </div>
          </div>

          <div className="grid grid-cols-3 border border-[#333333] divide-x divide-[#333333]">
            <button
              type="button"
              onClick={() =>
                isClientSession
                  ? remoteControl({ action: "prev" })
                  : queue.items.length > 0
                    ? queuePrev()
                    : !usingHostFallbackNp && activeApp && controlMusicApp(activeApp.app_name, "prev")
              }
              disabled={!canSkip}
              className="h-10 bg-black hover:bg-[#141414] flex items-center justify-center text-white disabled:opacity-35"
            >
              <SkipBack className="w-4 h-4 fill-current" />
            </button>
            <button
              type="button"
              onClick={() =>
                hasTransport
                  ? togglePlay()
                  : isClientSession
                    ? remoteControl({ action: "play_pause" })
                    : usingYt
                      ? ytControl.togglePlayPause()
                      : !usingHostFallbackNp && activeApp?.title
                        ? controlMusicApp(activeApp.app_name, "play_pause")
                        : currentQueue
                          ? queueJump(currentQueue.id)
                          : undefined
              }
              disabled={!canPlay}
              className="h-10 bg-white hover:bg-[#22e58b] text-black font-mono text-[11px] font-bold uppercase flex items-center justify-center gap-1.5 disabled:opacity-35"
            >
              {isPlaying ? <Pause className="w-4 h-4 fill-current" /> : <Play className="w-4 h-4 fill-current" />}
              {isPlaying ? "PAUSE" : "PLAY"}
            </button>
            <button
              type="button"
              onClick={() =>
                isClientSession
                  ? remoteControl({ action: "next" })
                  : queue.items.length > 0
                    ? queueNext()
                    : !usingHostFallbackNp && activeApp && controlMusicApp(activeApp.app_name, "next")
              }
              disabled={!canSkip}
              className="h-10 bg-black hover:bg-[#141414] flex items-center justify-center text-white disabled:opacity-35"
            >
              <SkipForward className="w-4 h-4 fill-current" />
            </button>
          </div>
        </section>

        {/* CENTER: Vertical Club Mixer Grid */}
        <section className="lg:col-span-7 flex flex-col">
          <div className="px-5 py-2 border-b border-[#262626] bg-[#080808]/50 flex items-center justify-between gap-2 font-mono text-[10px] uppercase tracking-[0.14em] text-white/50">
            <span>Vertical EQ Mixer</span>
            {host ? (
              <span className="text-[#22e58b] font-bold">LIVE HOST DSP</span>
            ) : (
              <button
                type="button"
                disabled={busy === "local_monitor"}
                onClick={toggleLocalMonitor}
                className={`px-2 py-0.5 font-bold transition-colors disabled:opacity-60 ${
                  localMonitor
                    ? "bg-[#22e58b] text-black"
                    : "border border-[#22e58b] text-[#22e58b] hover:bg-[#22e58b] hover:text-black"
                }`}
                title="Route this Mac's sound through Unison locally for real EQ & FFT without hosting a room"
              >
                {busy === "local_monitor"
                  ? "CHECKING…"
                  : localMonitor
                    ? "LIVE LOCAL EQ · STOP"
                    : "ENABLE LIVE EQ"}
              </button>
            )}
          </div>

          <div className="flex-1 grid grid-cols-4 divide-x divide-[#262626]">
            <VerticalFader
              label="Bass"
              sub="150Hz"
              valueLabel={eqSettings.low_db > 0 ? `+${eqSettings.low_db.toFixed(1)}` : eqSettings.low_db.toFixed(1)}
              value={eqSettings.low_db}
              min={-15}
              max={15}
              step={0.5}
              color="#ff2d55"
              bipolar
              onChange={(v) => setEqSettings({ ...eqSettings, low_db: v })}
              onReset={() => setEqSettings({ ...eqSettings, low_db: 0 })}
            />
            <VerticalFader
              label="Mid"
              sub="1kHz"
              valueLabel={eqSettings.mid_db > 0 ? `+${eqSettings.mid_db.toFixed(1)}` : eqSettings.mid_db.toFixed(1)}
              value={eqSettings.mid_db}
              min={-15}
              max={15}
              step={0.5}
              color="#ff9f0a"
              bipolar
              onChange={(v) => setEqSettings({ ...eqSettings, mid_db: v })}
              onReset={() => setEqSettings({ ...eqSettings, mid_db: 0 })}
            />
            <VerticalFader
              label="Treble"
              sub="6.5kHz"
              valueLabel={eqSettings.high_db > 0 ? `+${eqSettings.high_db.toFixed(1)}` : eqSettings.high_db.toFixed(1)}
              value={eqSettings.high_db}
              min={-15}
              max={15}
              step={0.5}
              color="#22e58b"
              bipolar
              onChange={(v) => setEqSettings({ ...eqSettings, high_db: v })}
              onReset={() => setEqSettings({ ...eqSettings, high_db: 0 })}
            />
            {host ? (
              <VerticalFader
                label="Gain"
                sub="Host"
                valueLabel={dbLabel(gainLocal).replace(" dB", "")}
                value={gainLocal}
                min={-60}
                max={6}
                step={0.5}
                color="#ffffff"
                onChange={setGainLocal}
                onCommit={(v) => setGain(v)}
                onReset={() => {
                  setGainLocal(0);
                  setGain(0);
                }}
              />
            ) : client ? (
              <VerticalFader
                label="Vol"
                sub="Spkr"
                valueLabel={`${clientVolLocal}%`}
                value={clientVolLocal}
                min={0}
                max={100}
                step={1}
                color="#22e58b"
                onChange={(v) => setClientVolLocal(Math.round(v))}
                onCommit={(v) => setLocalVolume(v / 100)}
              />
            ) : (
              <VerticalFader
                label="Vol"
                sub="Mac"
                valueLabel={systemMuted ? "MUTE" : `${sysVolLocal}%`}
                value={sysVolLocal}
                min={0}
                max={100}
                step={1}
                color="#ffffff"
                onChange={(v) => setSysVolLocal(Math.round(v))}
                onCommit={(v) => setSystemVolume(v)}
              />
            )}
          </div>

          <div className="border-t border-[#262626] grid grid-cols-6 divide-x divide-[#262626]">
            {EQ_PRESETS.map((p) => (
              <button
                key={p.label}
                type="button"
                onClick={() => setEqSettings(p.eq)}
                className="h-9 bg-black hover:bg-[#141414] font-mono text-[9.5px] font-bold uppercase text-white/80 hover:text-white"
              >
                {p.label}
              </button>
            ))}
            <button
              type="button"
              onClick={() => setEqSettings({ ...eqSettings, limiter_enabled: !eqSettings.limiter_enabled })}
              className={`h-9 font-mono text-[9.5px] font-bold uppercase ${
                eqSettings.limiter_enabled ? "bg-[#22e58b] text-black" : "bg-black text-white/60 hover:text-white"
              }`}
            >
              LIM
            </button>
            <button
              type="button"
              onClick={() => {
                if (client) setLocalMute(!client.local_muted);
                else if (host) {
                  const next = gainLocal <= -59.5 ? 0 : -60;
                  setGainLocal(next);
                  setGain(next);
                } else setSystemMuted(!systemMuted);
              }}
              className="h-9 bg-black hover:bg-[#141414] flex items-center justify-center text-white"
              title="Mute"
            >
              {(client && client.local_muted) || (!host && !client && systemMuted) ? (
                <VolumeX className="w-3.5 h-3.5 text-[#ff2d55]" />
              ) : (
                <Volume2 className="w-3.5 h-3.5" />
              )}
            </button>
          </div>
        </section>
      </div>

      {/* Row 3: Full-Width Sharp Spectrum Box */}
      {!hideSpectrum && <SpectrumAnalyzer />}
    </div>
  );
};
