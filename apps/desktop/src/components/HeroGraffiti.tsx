import React, { useEffect, useRef } from "react";
import { beatEnvelope, rgba } from "../lib/dj";
import { dbToNorm, getAlignedAudioLevels, sampleSpectrumBar } from "../lib/audioLevels";
import { useAppStore } from "../store/useAppStore";

const DEFAULT_BPM = 124;

interface Props {
  playing?: boolean;
}

/**
 * Pure glowing green vector wave lines ONLY:
 * - Music OFF: continuous parallel lines run from the sidebar edge (`x=0`)
 *   all the way across the banner, rising cleanly into the non-crossing,
 *   rounded-U Unison wave mark on the right, then continuing to the right edge.
 * - Music ON: smoothly morphs into long, bold full-width waves synced to the
 *   music (live stereo telemetry when hosting, BPM pulse when idle).
 */
export const HeroGraffiti: React.FC<Props> = ({ playing }) => {
  const { status, hostTelemetry, localMonitor, musicApps, ytPlayer, hostNowPlaying } = useAppStore();
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const beatOriginRef = useRef<number>(typeof performance !== "undefined" ? performance.now() : 0);

  const liveLevels =
    (status?.mode === "host" || localMonitor) && hostTelemetry
      ? {
          left: dbToNorm(hostTelemetry.level_db_per_channel?.[0]),
          right: dbToNorm(hostTelemetry.level_db_per_channel?.[1]),
          rms: dbToNorm(hostTelemetry.rms_db),
        }
      : null;

  const isClient = Boolean(status?.client);
  const appPlaying = isClient
    ? Boolean(hostNowPlaying?.playing)
    : musicApps.some((a) => a.playing) ||
      (ytPlayer.active && ytPlayer.playing) ||
      Boolean(status?.host && hostNowPlaying?.playing);
  const isPlaying = Boolean(
    playing ?? (appPlaying || status?.host?.transport?.playing || (liveLevels && liveLevels.rms > 0.03)),
  );

  const stateRef = useRef({ isPlaying, isClient, liveLevels });
  stateRef.current = { isPlaying, isClient, liveLevels };

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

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

    let raf = 0;
    let last = performance.now();
    let t = 0;
    let morph = 0;
    let amp = 0;
    const smoothSpec = new Array<number>(32).fill(0);
    let smoothBass = 0;
    let smoothMid = 0;
    let smoothHigh = 0;

    /**
     * Evaluate smooth non-crossing parallel wave offset for the real Unison logo
     * profile centered at `centerX`. Uses a rounded U-shaped center dip and twin
     * smoothly stepped nested wings so strands NEVER cross each other.
     */
    const logoOffsetY = (x: number, k: number, count: number, centerX: number, logoW: number, logoH: number) => {
      const frac = k / (count - 1); // 0 = top inner strand, 1 = bottom outer strand
      const s = (x - centerX) / (logoW * 0.5); // -1..1 across logo width
      const a = Math.abs(s);

      // Soft rounded U-valley (flat-ish bottom via 4th power envelope inside Gaussian)
      const valley = Math.exp(-Math.pow(a / 0.28, 2.4));

      // Twin smooth wing crests positioned outward progressively for each outer strand
      const crestPos = 0.42 + frac * 0.14;
      const crestWidth = 0.31 + frac * 0.08;
      const crest = Math.exp(-Math.pow((a - crestPos) / crestWidth, 2));

      // Progressive vertical offset keeps every strand cleanly parallel (zero crossing)
      const baseShift = (frac - 0.5) * 42;
      const crestHeight = (0.68 - frac * 0.32) * logoH;
      const valleyDepth = (0.52 - frac * 0.12) * logoH;

      // Smooth fade back to the flat horizontal line running to sidebar & right edge
      const logoEnv = Math.exp(-Math.pow(a / 1.05, 4));
      return baseShift * (0.28 + 0.72 * logoEnv) + (valleyDepth * valley - crestHeight * crest) * logoEnv;
    };

    const draw = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - last) / 1000));
      last = now;
      const s = stateRef.current;
      const w = canvas.clientWidth;
      const h = canvas.clientHeight;
      ctx.clearRect(0, 0, w, h);

      const live = getAlignedAudioLevels(now);
      const activePlaying = s.isPlaying || (s.isClient && live !== null && live.rms > 0.015);
      const targetMorph = activePlaying ? 1 : 0;
      morph += (targetMorph - morph) * (1 - Math.exp(-dt * 4.5));

      const hasRealFft = Boolean(live && live.spectrum.length === 32);

      const specAttack = 1 - Math.exp(-dt * 24);
      const specRelease = 1 - Math.exp(-dt * 7.5);
      for (let b = 0; b < 32; b++) {
        const target = activePlaying && hasRealFft ? Math.max(0, Math.min(1, live!.spectrum[b])) : 0;
        smoothSpec[b] += (target - smoothSpec[b]) * (target > smoothSpec[b] ? specAttack : specRelease);
      }
      const avgRange = (from: number, to: number) => {
        let sum = 0;
        for (let b = from; b < to; b++) sum += smoothSpec[b];
        return sum / Math.max(1, to - from);
      };
      smoothBass = hasRealFft ? avgRange(0, 8) : 0;
      smoothMid = hasRealFft ? avgRange(8, 20) : 0;
      smoothHigh = hasRealFft ? avgRange(20, 32) : 0;

      let targetAmp = 0;
      if (activePlaying) {
        const rms = live?.rms ?? (s.liveLevels ? s.liveLevels.rms : null);
        if (hasRealFft) {
          targetAmp = Math.max(0.16, Math.min(1, smoothBass * 0.55 + smoothMid * 0.3 + smoothHigh * 0.15 + (rms ?? 0) * 0.35));
        } else if (rms !== null) {
          targetAmp = Math.max(0.22, Math.min(1, rms * 1.35));
        } else {
          targetAmp = 0.42 + beatEnvelope(now, DEFAULT_BPM, beatOriginRef.current) * 0.58;
        }
      }
      amp += (targetAmp - amp) * (1 - Math.exp(-dt * (targetAmp > amp ? 18 : 6)));
      t += dt * (activePlaying ? 1.85 + amp * 1.45 + smoothBass * 0.9 : 0.25);

      const STRANDS = 6;
      const STEPS = 180;
      const baselineY = h * 0.56;
      const logoW = Math.min(w * 0.34, 340);
      const logoH = Math.min(h * 0.56, 134);
      const centerX = w - logoW * 0.62;

      for (let k = 0; k < STRANDS; k++) {
        const frac = k / (STRANDS - 1);
        const phase = k * 0.42;
        const thickness = 3.8 - frac * 1.8;

        const grad = ctx.createLinearGradient(0, 0, w, 0);
        // Pure acid-lime -> emerald green wave palette
        const rgb: [number, number, number] =
          k === 0 ? [184, 255, 0] : k < 3 ? [110, 245, 78] : k < 5 ? [34, 229, 139] : [16, 185, 129];
        const peakAlpha = 0.96 - frac * 0.34;
        grad.addColorStop(0, rgba(rgb, peakAlpha * 0.38));
        grad.addColorStop(0.42, rgba(rgb, peakAlpha * 0.52));
        grad.addColorStop(0.76, rgba(rgb, peakAlpha));
        grad.addColorStop(1, rgba(rgb, peakAlpha * 0.72));

        ctx.beginPath();
        for (let i = 0; i <= STEPS; i++) {
          const u = i / STEPS;
          const x = u * w;

          // Music OFF: flat continuous line from sidebar (x=0) -> rounded-U Unison logo -> right edge (x=w)
          const logoY = baselineY + logoOffsetY(x, k, STRANDS, centerX, logoW, logoH);
          const idleBreath = Math.sin(now * 0.0014 + frac * 1.1) * 1.1 * (1 - morph);

          // Music ON: long sweeping FFT-sculpted wave ribbons running edge-to-edge
          const waveBaseY = h * 0.5 + (frac - 0.5) * 32;
          const longEnvelope = 0.34 + 0.66 * Math.pow(u, 0.72);
          // Each strand tracks a distinct frequency range (top = highs, mid = vocals, bottom = bass)
          const strandBand =
            k < 2 ? smoothHigh : k < 4 ? smoothMid : smoothBass;
          const fftAtX = hasRealFft ? sampleSpectrumBar(smoothSpec, 0.08 + u * 0.84) : amp;
          const localEnergy = hasRealFft
            ? Math.max(0.08, Math.min(1.15, fftAtX * 0.78 + strandBand * 0.58))
            : amp;
          const bigAmp = (0.58 + 0.42 * Math.sin(frac * Math.PI)) * (h * 0.46) * localEnergy;
          const primaryWave = Math.sin(u * (3.8 + frac * 1.4) - t * 1.35 + phase) * 0.72;
          const secondaryWave = Math.cos(u * 7.6 + t * 0.88 - phase * 0.6) * 0.28;
          const musicY = waveBaseY + (primaryWave + secondaryWave) * bigAmp * longEnvelope;

          const y = logoY + idleBreath + (musicY - logoY) * morph;

          if (i === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }

        ctx.strokeStyle = grad;
        ctx.lineWidth = thickness;
        ctx.lineCap = "round";
        ctx.lineJoin = "round";
        ctx.stroke();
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
      ref={canvasRef}
      aria-hidden="true"
      className="pointer-events-none absolute inset-0 w-full h-full block"
    />
  );
};
