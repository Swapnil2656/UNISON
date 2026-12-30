import React, { useEffect, useRef, useState } from "react";
import {
  Music2,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
} from "lucide-react";
import { beatEnvelope, rgba } from "../lib/dj";
import { dbToNorm, getAlignedAudioLevels, sampleSpectrumBar } from "../lib/audioLevels";
import { useArtworkColor, type Rgb } from "../lib/artworkColor";
import { ytControl } from "../lib/ytController";
import { dbLabel, formatTime, musicSourceLabel, pickActiveMusicApp, useAppStore } from "../store/useAppStore";

const DEFAULT_BPM = 124;

const sliderFill = (pct: number, color = "#ffffff") =>
  ({
    "--slider-bg": `linear-gradient(to right, ${color} 0%, ${color} ${pct}%, #262626 ${pct}%, #262626 100%)`,
  }) as React.CSSProperties;

/** Full-height background visualizer inside the bottom player bar (hidden when paused). */
const PlayerVisualizer: React.FC<{
  playing: boolean;
  isClient: boolean;
  liveLevels: { left: number; right: number; rms: number } | null;
  artworkRgb: Rgb | null;
  artworkAccent: Rgb | null;
}> = ({ playing, isClient, liveLevels, artworkRgb, artworkAccent }) => {
  const ref = useRef<HTMLCanvasElement | null>(null);
  const beatOriginRef = useRef<number>(typeof performance !== "undefined" ? performance.now() : 0);
  const st = useRef({ playing, isClient, liveLevels, artworkRgb, artworkAccent });
  st.current = { playing, isClient, liveLevels, artworkRgb, artworkAccent };

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const BARS = 54;
    const vals = new Float32Array(BARS);
    const phases = Array.from({ length: BARS }, (_, i) => i * 0.42 + Math.sin(i * 1.43) * 1.6);
    let last = performance.now();
    let t = 0;
    let avgRms = 0.08;
    let raf = 0;
    const curBase: [number, number, number] = [34, 229, 139];

    const resize = () => {
      const r = canvas.getBoundingClientRect();
      const dpr = Math.min(window.devicePixelRatio || 1, 2);
      const nextW = Math.max(1, Math.floor(r.width * dpr));
      const nextH = Math.max(1, Math.floor(r.height * dpr));
      if (canvas.width !== nextW || canvas.height !== nextH) {
        canvas.width = nextW;
        canvas.height = nextH;
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    resize();
    const ro = new ResizeObserver(resize);
    ro.observe(canvas);

    const draw = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - last) / 1000));
      last = now;
      const s = st.current;
      t += dt * (DEFAULT_BPM / 36);
      const w = canvas.clientWidth;
      const h = canvas.clientHeight;
      ctx.clearRect(0, 0, w, h);

      const targetBase: Rgb = s.artworkRgb ?? [34, 229, 139];
      const colorStep = 1 - Math.exp(-dt * 4.5);
      curBase[0] += (targetBase[0] - curBase[0]) * colorStep;
      curBase[1] += (targetBase[1] - curBase[1]) * colorStep;
      curBase[2] += (targetBase[2] - curBase[2]) * colorStep;
      const smoothBase: Rgb = [Math.round(curBase[0]), Math.round(curBase[1]), Math.round(curBase[2])];

      const gap = 5;
      const bw = Math.max(4, (w - gap * (BARS - 1)) / BARS);
      const attack = 1 - Math.exp(-dt * 24);
      const release = 1 - Math.exp(-dt * 6.8);

      const live = getAlignedAudioLevels(now);
      const isActive = s.playing || (s.isClient && live !== null && live.rms > 0.015);
      canvas.style.opacity = isActive ? "1" : "0";
      let kick = 0;
      if (isActive && live !== null) {
        avgRms += (live.rms - avgRms) * (1 - Math.exp(-dt * 2.5));
        if (live.rms > 0.1 && live.rms > avgRms * 1.18) {
          kick = Math.min(1, (live.rms - avgRms) * 3.5);
        }
      } else if (isActive && s.liveLevels !== null) {
        avgRms += (s.liveLevels.rms - avgRms) * (1 - Math.exp(-dt * 2.5));
        if (s.liveLevels.rms > 0.1 && s.liveLevels.rms > avgRms * 1.18) {
          kick = Math.min(1, (s.liveLevels.rms - avgRms) * 3.5);
        }
      } else if (isActive) {
        kick = beatEnvelope(now, DEFAULT_BPM, beatOriginRef.current);
      }

      for (let i = 0; i < BARS; i++) {
        const pos = i / (BARS - 1);
        let target = 0;

        if (isActive) {
          if (live !== null && live.spectrum.length > 0) {
            // True 60 fps post-EQ 32-band FFT interpolated across all 54 bars,
            // latency-aligned to when sound actually leaves the speakers.
            target = sampleSpectrumBar(live.spectrum, pos);
          } else if (live !== null) {
            if (live.rms > 0.008) {
              const ch = pos < 0.5 ? live.left : live.right;
              target = Math.max(0, Math.min(1, (ch * 0.68 + live.rms * 0.32 + kick * 0.25) * 1.15));
            }
          } else if (s.liveLevels !== null) {
            if (s.liveLevels.rms > 0.008) {
              const ch = pos < 0.5 ? s.liveLevels.left : s.liveLevels.right;
              const energy = ch * 0.68 + s.liveLevels.rms * 0.32 + kick * 0.25;
              const texture =
                0.56 +
                0.28 * Math.sin(t * 2.2 + phases[i]) +
                0.16 * Math.cos(t * 3.6 - i * 0.6);
              target = Math.max(0, Math.min(1, energy * texture * 1.05));
            }
          } else {
            const eqShape = 0.45 + 0.55 * Math.sin(pos * Math.PI * 0.92 + 0.12);
            const subWave =
              0.48 +
              0.3 * Math.sin(t * 1.8 + phases[i]) +
              0.22 * Math.cos(t * 2.9 - i * 0.55);
            target = Math.max(0, Math.min(0.96, (0.28 + kick * 0.72) * subWave * eqShape * 1.12));
          }
        }

        vals[i] += (target - vals[i]) * (target > vals[i] ? attack : release);

        const bh = vals[i] * (h - 2);
        const x = i * (bw + gap);
        if (bh >= 0.8) {
          const r = Math.min(bw * 0.5, bh);
          ctx.fillStyle = rgba(smoothBase, 0.54);
          ctx.beginPath();
          ctx.roundRect(x, h - bh, bw, bh, [r, r, 0, 0]);
          ctx.fill();
        }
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
    <canvas
      ref={ref}
      aria-hidden="true"
      className="pointer-events-none absolute right-0 top-0 bottom-0 z-0 h-full transition-opacity duration-200"
      style={{ width: "100vw", opacity: playing ? 1 : 0 }}
    />
  );
};

/** Wireframe bottom horizontal bar aligned right of the full-height sidebar. */
export const PlayerBar: React.FC<{ leftOffset?: number }> = ({ leftOffset = 0 }) => {
  const {
    status,
    hostTelemetry,
    queue,
    musicApps,
    togglePlay,
    seek,
    queueNext,
    queuePrev,
    setGain,
    setLocalVolume,
    setLocalMute,
    systemVolume,
    systemMuted,
    refreshSystemVolume,
    setSystemVolume,
    setSystemMuted,
    refreshMusicApps,
    controlMusicApp,
    seekMusicApp,
    queueJump,
    remoteControl,
    localMonitor,
    ytPlayer,
    hostNowPlaying,
    setView,
  } = useAppStore();

  const host = status?.host;
  const client = status?.client;
  const hasTransport = Boolean(host?.transport);
  const hasQueue = queue.items.length > 0;
  const currentQueueItem = queue.items.find((i) => i.id === queue.current_id) ?? null;
  const activeApp = pickActiveMusicApp(musicApps, currentQueueItem?.source);

  useEffect(() => {
    refreshMusicApps();
    refreshSystemVolume();
    const timer = setInterval(refreshMusicApps, 3000);
    const volTimer = setInterval(refreshSystemVolume, 5000);
    return () => {
      clearInterval(timer);
      clearInterval(volTimer);
    };
  }, [refreshMusicApps, refreshSystemVolume]);

  const [gainLocal, setGainLocal] = useState(host?.gain_db ?? 0);
  const [clientVolLocal, setClientVolLocal] = useState(client?.local_volume ?? 1);
  const [sysVolLocal, setSysVolLocal] = useState(systemVolume);
  const [scrubMs, setScrubMs] = useState<number | null>(null);
  const prevGainRef = useRef<number>(0);

  useEffect(() => {
    if (host) setGainLocal(host.gain_db);
  }, [host?.gain_db]);
  useEffect(() => {
    if (client) setClientVolLocal(client.local_volume);
  }, [client?.local_volume]);
  useEffect(() => {
    setSysVolLocal(systemVolume);
  }, [systemVolume]);

  const usingTransport = hasTransport;
  const isClientSession = Boolean(client);
  const usingRemoteNp = !usingTransport && isClientSession;
  const usingHostFallbackNp =
    !usingTransport &&
    !isClientSession &&
    Boolean(host) &&
    !ytPlayer.active &&
    !activeApp?.playing &&
    Boolean(hostNowPlaying?.title) &&
    Boolean(hostNowPlaying?.playing);
  const usingNp = usingRemoteNp || usingHostFallbackNp;
  const usingYt = !usingTransport && !usingNp && ytPlayer.active;
  const usingMusicApp = !usingTransport && !usingNp && !usingYt && activeApp !== null;
  const isPlaying = usingTransport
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
  const sourcePosMs = usingTransport
    ? hostTelemetry?.position_ms ?? host?.transport?.position_ms ?? 0
    : usingNp
      ? hostNowPlaying?.position_ms ?? 0
      : usingYt
        ? ytPlayer.positionMs
        : activeApp?.position_ms ?? 0;
  const durationMs = usingTransport
    ? hostTelemetry?.duration_ms ?? host?.transport?.duration_ms ?? 0
    : usingNp
      ? hostNowPlaying?.duration_ms ?? 0
      : usingYt
        ? ytPlayer.durationMs
        : activeApp?.duration_ms ?? 0;

  const syncRef = useRef({ pos: sourcePosMs, at: performance.now(), playing: isPlaying });
  const [elapsedMs, setElapsedMs] = useState(sourcePosMs);

  useEffect(() => {
    syncRef.current = { pos: sourcePosMs, at: performance.now(), playing: isPlaying };
    setElapsedMs(sourcePosMs);
  }, [sourcePosMs, isPlaying, activeApp?.title, host?.transport?.file_name, hostNowPlaying?.title]);

  useEffect(() => {
    if (!isPlaying) return;
    const id = setInterval(() => {
      const next = syncRef.current.pos + (performance.now() - syncRef.current.at);
      setElapsedMs(durationMs > 0 ? Math.min(durOrInf(durationMs), next) : next);
    }, 250);
    return () => clearInterval(id);
  }, [isPlaying, durationMs]);

  const durOrInf = (d: number) => (d > 0 ? d : Infinity);
  const displayPosMs = scrubMs ?? elapsedMs;
  const progressPct = durationMs > 0 ? Math.max(0, Math.min(100, (displayPosMs / durationMs) * 100)) : 0;

  const title = usingTransport
    ? host?.transport?.file_name ?? currentQueueItem?.title ?? "Playing"
    : usingNp
      ? hostNowPlaying?.title || "Live Audio"
      : usingYt
        ? ytPlayer.title || currentQueueItem?.title || "YouTube Music"
        : activeApp?.title
          ? activeApp.title
          : currentQueueItem
            ? currentQueueItem.title
            : activeApp
              ? activeApp.app_name === "Music"
                ? "Apple Music"
                : activeApp.app_name
              : "Nothing playing";

  const subtitle = usingTransport
    ? isPlaying
      ? "Live Broadcast"
      : "Paused"
    : usingNp
      ? [
          hostNowPlaying?.artist || (usingRemoteNp ? client?.host_name : null),
          hostNowPlaying?.source ? musicSourceLabel(hostNowPlaying.source) : "Host Stream",
        ]
          .filter(Boolean)
          .join(" · ")
      : usingYt
        ? "YouTube Music · In-App"
        : activeApp?.title
          ? [activeApp.artist, activeApp.app_name === "Music" ? "Apple Music" : activeApp.app_name]
              .filter(Boolean)
              .join(" · ") || (activeApp.playing ? "Playing" : "Paused")
          : currentQueueItem
            ? `Queue · ${musicSourceLabel(currentQueueItem.source)}`
            : "Spotify / Apple Music";

  const artworkUrl = usingNp
    ? hostNowPlaying?.artwork_url ?? null
    : usingYt
      ? ytPlayer.videoId
        ? `https://i.ytimg.com/vi/${ytPlayer.videoId}/hqdefault.jpg`
        : null
      : usingMusicApp
        ? activeApp?.artwork_url ?? null
        : null;
  const artworkColor = useArtworkColor(artworkUrl);
  const canPlayPause =
    usingTransport ||
    usingRemoteNp ||
    isClientSession ||
    usingYt ||
    (!usingHostFallbackNp && (usingMusicApp || Boolean(currentQueueItem)));
  const canSkip =
    isClientSession || hasQueue || (!usingHostFallbackNp && usingMusicApp);
  const canSeek =
    durationMs > 0 && (usingTransport || usingRemoteNp || usingYt || (!usingHostFallbackNp && usingMusicApp));

  const commitSeek = (targetMs: number) => {
    const clamped = Math.max(0, Math.min(durationMs, Math.round(targetMs)));
    syncRef.current = { pos: clamped, at: performance.now(), playing: isPlaying };
    setElapsedMs(clamped);
    setScrubMs(null);
    if (usingTransport) seek(clamped);
    else if (usingRemoteNp) remoteControl({ action: "seek", position_ms: clamped });
    else if (usingYt) ytControl.seekMs(clamped);
    else if (activeApp) seekMusicApp(activeApp.app_name, clamped);
  };

  const calcSeekMs = (e: React.PointerEvent<HTMLDivElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || durationMs <= 0) return 0;
    return Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width)) * durationMs;
  };

  const isHost = Boolean(host);
  const isClient = Boolean(client);
  const isMuted = isClient ? Boolean(client?.local_muted) : isHost ? gainLocal <= -59.5 : systemMuted;
  const hostGainPct = Math.round(((gainLocal + 60) / 66) * 100);
  const clientVolPct = Math.round(clientVolLocal * 100);

  const toggleMute = () => {
    if (isClient && client) setLocalMute(!client.local_muted);
    else if (isHost) {
      if (gainLocal <= -59.5) {
        const restore = prevGainRef.current > -59.5 ? prevGainRef.current : 0;
        setGainLocal(restore);
        setGain(restore);
      } else {
        prevGainRef.current = gainLocal;
        setGainLocal(-60);
        setGain(-60);
      }
    } else setSystemMuted(!systemMuted);
  };

  const liveLevels =
    (host || localMonitor) && hostTelemetry
      ? {
          left: dbToNorm(hostTelemetry.level_db_per_channel?.[0]),
          right: dbToNorm(hostTelemetry.level_db_per_channel?.[1]),
          rms: dbToNorm(hostTelemetry.rms_db),
        }
      : null;

  return (
    <footer
      aria-label="Global playback bar"
      className="fixed right-0 bottom-0 h-[96px] z-30 bg-transparent border-t border-[#262626] overflow-hidden transition-[left] duration-200 ease-out"
      style={{ left: leftOffset }}
    >
      <PlayerVisualizer
        playing={isPlaying}
        isClient={isClientSession}
        liveLevels={liveLevels}
        artworkRgb={artworkColor.rgb}
        artworkAccent={artworkColor.accent}
      />

      <div className="relative z-10 h-full w-full grid grid-cols-5 divide-x divide-[#262626]">

      {/* Cell 1 (20% — aligns pixel-for-pixel with scene grid line 1) */}
      <button
        type="button"
        onClick={() => setView("dj")}
        className="col-span-1 min-w-0 px-3 flex items-center gap-3 text-left hover:bg-[#0c0c0c] transition-colors"
        title="Open Sound Deck"
      >
        <div className="w-11 h-11 border border-[#303030] bg-[#0a0a0a] overflow-hidden shrink-0 flex items-center justify-center">
          {artworkUrl ? (
            <img src={artworkUrl} alt={title} className="w-full h-full object-cover" />
          ) : (
            <Music2 className="w-4 h-4 text-white/40" />
          )}
        </div>
        <div className="min-w-0">
          <div className="text-[12.5px] font-bold text-white truncate">{title}</div>
          <div className="font-mono text-[10px] uppercase tracking-[0.06em] text-white/50 truncate mt-0.5">
            {subtitle}
          </div>
        </div>
      </button>

      {/* Cell 2 (60% — centered spacious borderless transport + balanced scrubber) */}
      <div className="col-span-3 min-w-0 px-6 flex flex-col justify-center gap-3">
        <div className="flex items-center justify-center gap-7">
          <button
            type="button"
            onClick={() =>
              isClientSession
                ? remoteControl({ action: "prev" })
                : hasQueue
                  ? queuePrev()
                  : !usingHostFallbackNp && activeApp?.title
                    ? controlMusicApp(activeApp.app_name, "prev")
                    : undefined
            }
            disabled={!canSkip}
            className="w-10 h-9 flex items-center justify-center text-white/80 hover:text-white transition-colors disabled:opacity-30"
            aria-label="Previous"
          >
            <SkipBack className="w-5 h-5 fill-current" />
          </button>
          <button
            type="button"
            onClick={() =>
              usingTransport
                ? togglePlay()
                : isClientSession
                  ? remoteControl({ action: "play_pause" })
                  : usingYt
                    ? ytControl.togglePlayPause()
                    : !usingHostFallbackNp && activeApp?.title
                      ? controlMusicApp(activeApp.app_name, "play_pause")
                      : currentQueueItem
                        ? queueJump(currentQueueItem.id)
                        : undefined
            }
            disabled={!canPlayPause}
            className="w-14 h-9 flex items-center justify-center bg-white text-black hover:bg-[#22e58b] transition-colors disabled:opacity-35"
            aria-label={isPlaying ? "Pause" : "Play"}
          >
            {isPlaying ? <Pause className="w-4.5 h-4.5 fill-current" /> : <Play className="w-4.5 h-4.5 fill-current" />}
          </button>
          <button
            type="button"
            onClick={() =>
              isClientSession
                ? remoteControl({ action: "next" })
                : hasQueue
                  ? queueNext()
                  : !usingHostFallbackNp && activeApp?.title
                    ? controlMusicApp(activeApp.app_name, "next")
                    : undefined
            }
            disabled={!canSkip}
            className="w-10 h-9 flex items-center justify-center text-white/80 hover:text-white transition-colors disabled:opacity-30"
            aria-label="Next"
          >
            <SkipForward className="w-5 h-5 fill-current" />
          </button>
        </div>

        <div className="flex items-center gap-2.5">
          <span className="font-mono text-[10px] text-white/55 tabular w-9 text-right shrink-0">
            {durationMs > 0 ? formatTime(displayPosMs) : "00:00"}
          </span>

          <div
            role={canSeek ? "slider" : "progressbar"}
            tabIndex={canSeek ? 0 : -1}
            aria-label="Track progress"
            aria-valuemin={0}
            aria-valuemax={durationMs || 100}
            aria-valuenow={Math.round(displayPosMs)}
            onPointerDown={(e) => {
              if (!canSeek) return;
              e.currentTarget.setPointerCapture(e.pointerId);
              setScrubMs(calcSeekMs(e));
            }}
            onPointerMove={(e) => {
              if (canSeek && scrubMs !== null && e.buttons === 1) setScrubMs(calcSeekMs(e));
            }}
            onPointerUp={(e) => {
              if (canSeek && scrubMs !== null) commitSeek(calcSeekMs(e));
            }}
            onPointerCancel={() => setScrubMs(null)}
            className={`flex-1 h-3 flex items-center ${canSeek ? "cursor-pointer touch-none select-none" : ""}`}
          >
            <div className="w-full h-[3px] bg-[#262626] relative">
              <div
                className="h-full"
                style={{
                  width: `${progressPct}%`,
                  background: "#ffffff",
                }}
              />
            </div>
          </div>

          <span className="font-mono text-[10px] text-white/55 tabular w-9 shrink-0">
            {durationMs > 0 ? formatTime(durationMs) : "--:--"}
          </span>
        </div>
      </div>

      {/* Cell 3 (20% — aligns pixel-for-pixel with scene grid line 4) */}
      <div className="col-span-1 min-w-0 px-3 flex items-center gap-2">
        <button
          type="button"
          onClick={toggleMute}
          className={`shrink-0 ${isMuted ? "text-[#ff2d55]" : "text-white/75 hover:text-white"}`}
          aria-label="Mute"
        >
          {isMuted ? <VolumeX className="w-4 h-4" /> : <Volume2 className="w-4 h-4" />}
        </button>

        {isHost ? (
          <>
            <input
              type="range"
              min={-60}
              max={6}
              step={0.5}
              value={gainLocal}
              style={sliderFill(hostGainPct)}
              onChange={(e) => setGainLocal(Number(e.target.value))}
              onPointerUp={() => setGain(gainLocal)}
              onDoubleClick={() => {
                setGainLocal(0);
                setGain(0);
              }}
              className="lg-slider flex-1 min-w-0"
            />
            <span className="font-mono text-[10px] text-white/65 tabular w-10 text-right shrink-0">
              {dbLabel(gainLocal)}
            </span>
          </>
        ) : isClient ? (
          <>
            <input
              type="range"
              min={0}
              max={100}
              value={clientVolPct}
              style={sliderFill(clientVolPct, isMuted ? "#555555" : "#22e58b")}
              onChange={(e) => setClientVolLocal(Number(e.target.value) / 100)}
              onPointerUp={() => setLocalVolume(clientVolLocal)}
              className="lg-slider flex-1 min-w-0"
            />
            <span className="font-mono text-[10px] text-white/65 tabular w-8 text-right shrink-0">
              {clientVolPct}%
            </span>
          </>
        ) : (
          <>
            <input
              type="range"
              min={0}
              max={100}
              value={sysVolLocal}
              style={sliderFill(sysVolLocal, isMuted ? "#555555" : "#ffffff")}
              onChange={(e) => setSysVolLocal(Number(e.target.value))}
              onPointerUp={() => setSystemVolume(sysVolLocal)}
              className="lg-slider flex-1 min-w-0"
            />
            <span className="font-mono text-[10px] text-white/65 tabular w-8 text-right shrink-0">
              {systemMuted ? "MUTE" : `${sysVolLocal}%`}
            </span>
          </>
        )}
      </div>
      </div>
    </footer>
  );
};
