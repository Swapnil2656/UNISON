import { listen } from "@tauri-apps/api/event";

export interface RawAudioLevelsEvent {
  left_db: number;
  right_db: number;
  rms_db: number;
  spectrum: number[];
  delay_ms: number;
}

export interface AlignedAudioLevels {
  left: number;
  right: number;
  rms: number;
  spectrum: number[];
  delayMs: number;
}

interface TimestampedSample extends AlignedAudioLevels {
  at: number;
}

const MAX_SAMPLES = 180; // ~3 seconds at 60 fps
const STALE_MS = 450;

const ring: TimestampedSample[] = [];
let latestAt = 0;
let listenerStarted = false;

export const dbToNorm = (db: number | undefined) => {
  if (db === undefined || !Number.isFinite(db)) return 0;
  return Math.max(0, Math.min(1, (db + 56) / 52));
};

function startListener() {
  if (listenerStarted) return;
  listenerStarted = true;
  listen<RawAudioLevelsEvent>("audio_levels", (e) => {
    const p = e.payload;
    const now = performance.now();
    latestAt = now;
    ring.push({
      at: now,
      left: dbToNorm(p.left_db),
      right: dbToNorm(p.right_db),
      rms: dbToNorm(p.rms_db),
      spectrum: Array.isArray(p.spectrum) ? p.spectrum : [],
      delayMs: Math.max(0, Math.min(1500, p.delay_ms ?? 0)),
    });
    if (ring.length > MAX_SAMPLES) {
      ring.splice(0, ring.length - MAX_SAMPLES);
    }
  }).catch(() => {
    listenerStarted = false;
  });
}

/**
 * Returns the 60 fps post-EQ audio levels & 32-band FFT spectrum delayed by
 * the host/monitor playout latency so visuals bounce right when sound leaves
 * the speakers (zero React re-renders).
 */
export function getAlignedAudioLevels(now = performance.now()): AlignedAudioLevels | null {
  startListener();
  if (ring.length === 0 || now - latestAt > STALE_MS) return null;

  const latest = ring[ring.length - 1];
  const targetAt = now - latest.delayMs;

  // Walk backwards for the newest sample captured at or before `targetAt`
  for (let i = ring.length - 1; i >= 0; i--) {
    if (ring[i].at <= targetAt) return ring[i];
  }
  return ring[0];
}

/** Smoothly interpolate a 32-band logarithmic FFT spectrum to any normalized bar position (0..1). */
export function sampleSpectrumBar(spectrum: number[], pos01: number): number {
  const n = spectrum.length;
  if (n === 0) return 0;
  const f = Math.max(0, Math.min(1, pos01)) * (n - 1);
  const lo = Math.floor(f);
  const hi = Math.min(n - 1, lo + 1);
  const frac = f - lo;
  return Math.max(0, Math.min(1, spectrum[lo] * (1 - frac) + spectrum[hi] * frac));
}
