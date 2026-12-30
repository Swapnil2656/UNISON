import React, { useEffect, useRef } from "react";
import { useArtworkColor, type Rgb } from "../lib/artworkColor";
import { dbToNorm, getAlignedAudioLevels } from "../lib/audioLevels";
import { beatEnvelope } from "../lib/dj";
import { pickActiveMusicApp, useAppStore } from "../store/useAppStore";

const DEFAULT_RGB: Rgb = [34, 229, 139];
const DEFAULT_BPM = 124;

/**
 * Universal bottom-to-1/4-screen ambient glow synced to the playing track and
 * dynamically colored from the active song's album banner.
 */
export const AmbientBottomGlow: React.FC = () => {
  const { status, hostTelemetry, localMonitor, musicApps, queue, ytPlayer, hostNowPlaying } = useAppStore();
  const beatOriginRef = useRef<number>(typeof performance !== "undefined" ? performance.now() : 0);

  const host = status?.host;
  const client = status?.client;
  const isClient = Boolean(client);
  const usingTransport = Boolean(host?.transport);
  const usingRemoteNp = !usingTransport && isClient;
  const currentQueue = queue.items.find((i) => i.id === queue.current_id) ?? null;
  const activeApp = pickActiveMusicApp(musicApps, currentQueue?.source);
  const usingHostFallbackNp =
    !usingTransport &&
    !isClient &&
    Boolean(host) &&
    !ytPlayer.active &&
    !activeApp?.playing &&
    Boolean(hostNowPlaying?.title) &&
    Boolean(hostNowPlaying?.playing);
  const usingNp = usingRemoteNp || usingHostFallbackNp;
  const usingYt = !usingTransport && !usingNp && ytPlayer.active;
  const artworkUrl = usingNp
    ? hostNowPlaying?.artwork_url ?? null
    : usingYt
      ? ytPlayer.videoId
        ? `https://i.ytimg.com/vi/${ytPlayer.videoId}/hqdefault.jpg`
        : null
      : !usingTransport
        ? activeApp?.artwork_url ?? null
        : null;
  const artworkColor = useArtworkColor(artworkUrl);

  const liveRms =
    (host || localMonitor) && hostTelemetry ? dbToNorm(hostTelemetry.rms_db) : null;
  const liveBass =
    (host || localMonitor) && hostTelemetry?.spectrum?.length
      ? (hostTelemetry.spectrum[0] +
          hostTelemetry.spectrum[1] +
          hostTelemetry.spectrum[2] +
          hostTelemetry.spectrum[3] +
          hostTelemetry.spectrum[4]) /
        5
      : null;

  const isPlaying = Boolean(
    usingTransport
      ? host?.transport?.playing
      : usingRemoteNp
        ? hostNowPlaying?.playing
        : usingHostFallbackNp
          ? hostNowPlaying?.playing
          : usingYt
            ? ytPlayer.playing
            : activeApp?.playing || (liveRms !== null && liveRms > 0.025),
  );

  const targetRgb: Rgb = artworkColor.rgb ?? DEFAULT_RGB;

  const glowRef = useRef<HTMLDivElement | null>(null);
  const stateRef = useRef({ isPlaying, isClient, liveRms, liveBass, targetRgb });
  stateRef.current = { isPlaying, isClient, liveRms, liveBass, targetRgb };

  useEffect(() => {
    const el = glowRef.current;
    if (!el) return;

    let raf = 0;
    let last = performance.now();
    let level = 0;
    let avgRms = 0.08;
    const curRgb: [number, number, number] = [...stateRef.current.targetRgb];

    const tick = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - last) / 1000));
      last = now;
      const s = stateRef.current;

      // Smoothly crossfade color toward the current track's album art color
      const colorStep = 1 - Math.exp(-dt * 4.0);
      curRgb[0] += (s.targetRgb[0] - curRgb[0]) * colorStep;
      curRgb[1] += (s.targetRgb[1] - curRgb[1]) * colorStep;
      curRgb[2] += (s.targetRgb[2] - curRgb[2]) * colorStep;

      const live = getAlignedAudioLevels(now);
      const activePlaying = s.isPlaying || (s.isClient && live !== null && live.rms > 0.015);
      let targetLevel = 0;
      if (activePlaying) {
        const rms = live?.rms ?? s.liveRms;
        const bass =
          live && live.spectrum.length >= 5
            ? (live.spectrum[0] +
                live.spectrum[1] +
                live.spectrum[2] +
                live.spectrum[3] +
                live.spectrum[4]) /
              5
            : s.liveBass;
        if (rms !== null) {
          avgRms += (rms - avgRms) * (1 - Math.exp(-dt * 2.5));
          const kick =
            rms > 0.08 && rms > avgRms * 1.15
              ? Math.min(1, (rms - avgRms) * 3.8)
              : 0;
          const b = bass ?? rms;
          targetLevel = Math.max(0.18, Math.min(1, b * 0.65 + rms * 0.35 + kick * 0.45));
        } else {
          const beat = beatEnvelope(now, DEFAULT_BPM, beatOriginRef.current);
          targetLevel = 0.34 + beat * 0.66;
        }
      }

      level += (targetLevel - level) * (1 - Math.exp(-dt * (targetLevel > level ? 18 : 5.2)));

      if (level < 0.004) {
        el.style.opacity = "0";
      } else {
        const r = Math.round(curRgb[0]);
        const g = Math.round(curRgb[1]);
        const b = Math.round(curRgb[2]);
        const coreAlpha = (0.20 + level * 0.34).toFixed(3);
        const midAlpha = (0.08 + level * 0.16).toFixed(3);
        el.style.opacity = "1";
        el.style.background = `
          radial-gradient(ellipse 95% 95% at 50% 100%, rgba(${r}, ${g}, ${b}, ${coreAlpha}) 0%, rgba(${r}, ${g}, ${b}, ${midAlpha}) 38%, rgba(${r}, ${g}, ${b}, 0) 92%),
          linear-gradient(to top, rgba(${r}, ${g}, ${b}, ${(0.14 + level * 0.22).toFixed(3)}) 0%, rgba(${r}, ${g}, ${b}, ${(0.06 + level * 0.10).toFixed(3)}) 34%, rgba(${r}, ${g}, ${b}, 0) 100%)
        `;
      }

      raf = requestAnimationFrame(tick);
    };

    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, []);

  return (
    <div
      ref={glowRef}
      aria-hidden="true"
      className="pointer-events-none fixed left-0 right-0 bottom-0 h-[50vh] z-[4]"
      style={{ opacity: 0, transition: "none" }}
    />
  );
};
