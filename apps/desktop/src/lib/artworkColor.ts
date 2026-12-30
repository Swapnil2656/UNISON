import { useEffect, useState } from "react";

export type Rgb = [number, number, number];

export interface ArtworkPalette {
  rgb: Rgb | null;
  accent: Rgb | null;
}

const CACHE = new Map<string, { rgb: Rgb; accent: Rgb }>();

const cacheKey = (url: string) =>
  url.length > 160 ? `${url.length}:${url.slice(0, 64)}:${url.slice(-64)}` : url;

const rgbToHsl = (r: number, g: number, b: number): [number, number, number] => {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) * 0.5;
  if (max === min) return [0, 0, l];
  const d = max - min;
  const s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
  let h = 0;
  if (max === rn) h = (gn - bn) / d + (gn < bn ? 6 : 0);
  else if (max === gn) h = (bn - rn) / d + 2;
  else h = (rn - gn) / d + 4;
  return [h * 60, s, l];
};

const hslToRgbLocal = (h: number, s: number, l: number): Rgb => {
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const hp = ((h % 360) + 360) % 360 / 60;
  const x = c * (1 - Math.abs((hp % 2) - 1));
  let r1 = 0;
  let g1 = 0;
  let b1 = 0;
  if (hp < 1) [r1, g1, b1] = [c, x, 0];
  else if (hp < 2) [r1, g1, b1] = [x, c, 0];
  else if (hp < 3) [r1, g1, b1] = [0, c, x];
  else if (hp < 4) [r1, g1, b1] = [0, x, c];
  else if (hp < 5) [r1, g1, b1] = [x, 0, c];
  else [r1, g1, b1] = [c, 0, x];
  const m = l - c * 0.5;
  return [
    Math.round((r1 + m) * 255),
    Math.round((g1 + m) * 255),
    Math.round((b1 + m) * 255),
  ];
};

function extractFromImage(img: HTMLImageElement): { rgb: Rgb; accent: Rgb } | null {
  const SIZE = 32;
  const canvas = document.createElement("canvas");
  canvas.width = SIZE;
  canvas.height = SIZE;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;

  try {
    ctx.drawImage(img, 0, 0, SIZE, SIZE);
    const { data } = ctx.getImageData(0, 0, SIZE, SIZE);

    // 24 hue buckets (15° each) so saturated dominant tones win cleanly
    const BUCKETS = 24;
    const weights = new Float64Array(BUCKETS);
    const sumR = new Float64Array(BUCKETS);
    const sumG = new Float64Array(BUCKETS);
    const sumB = new Float64Array(BUCKETS);

    let fallbackW = 0;
    let fbR = 0;
    let fbG = 0;
    let fbB = 0;

    for (let i = 0; i < data.length; i += 4) {
      const a = data[i + 3];
      if (a < 180) continue;
      const r = data[i];
      const g = data[i + 1];
      const b = data[i + 2];
      const [h, s, l] = rgbToHsl(r, g, b);

      if (l < 0.08 || l > 0.94) continue;
      const fw = 0.25 + l;
      fallbackW += fw;
      fbR += r * fw;
      fbG += g * fw;
      fbB += b * fw;

      if (s < 0.16) continue;
      // Favor rich saturated mid-tones (classic album-art glow extraction)
      const lumWeight = 1 - Math.abs(l - 0.52) * 1.4;
      const w = (0.2 + s * s * 2.2) * Math.max(0.15, lumWeight);
      const idx = Math.floor(h / (360 / BUCKETS)) % BUCKETS;
      weights[idx] += w;
      sumR[idx] += r * w;
      sumG[idx] += g * w;
      sumB[idx] += b * w;
    }

    let bestIdx = -1;
    let bestW = 0;
    for (let i = 0; i < BUCKETS; i++) {
      if (weights[i] > bestW) {
        bestW = weights[i];
        bestIdx = i;
      }
    }

    let r = 34;
    let g = 229;
    let b = 139;
    if (bestIdx >= 0 && bestW > 0) {
      r = sumR[bestIdx] / bestW;
      g = sumG[bestIdx] / bestW;
      b = sumB[bestIdx] / bestW;
    } else if (fallbackW > 0) {
      r = fbR / fallbackW;
      g = fbG / fallbackW;
      b = fbB / fallbackW;
    }

    // Lift saturation/lightness gently so dark covers still produce a vivid glow
    const [h, s, l] = rgbToHsl(r, g, b);
    const boostedS = s < 0.14 ? s : Math.max(0.58, Math.min(0.95, s * 1.18));
    const boostedL = Math.max(0.48, Math.min(0.62, l));
    const accentL = Math.max(0.68, Math.min(0.84, boostedL + 0.18));

    return {
      rgb: hslToRgbLocal(h, boostedS, boostedL),
      accent: hslToRgbLocal(h, Math.max(0.45, boostedS * 0.92), accentL),
    };
  } catch {
    return null;
  }
}

/**
 * Extracts the dominant vibrant RGB color from a track's album artwork (`data:` URI).
 * Returns `{ rgb: null, accent: null }` when no artwork is available.
 */
export function useArtworkColor(artworkUrl: string | null | undefined): ArtworkPalette {
  const [palette, setPalette] = useState<ArtworkPalette>({ rgb: null, accent: null });

  useEffect(() => {
    if (!artworkUrl) {
      setPalette({ rgb: null, accent: null });
      return;
    }
    const key = cacheKey(artworkUrl);
    const cached = CACHE.get(key);
    if (cached) {
      setPalette(cached);
      return;
    }

    let cancelled = false;
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      if (cancelled) return;
      const result = extractFromImage(img);
      if (result) {
        if (CACHE.size > 48) {
          const oldest = CACHE.keys().next().value;
          if (oldest) CACHE.delete(oldest);
        }
        CACHE.set(key, result);
        setPalette(result);
      } else {
        setPalette({ rgb: null, accent: null });
      }
    };
    img.onerror = () => {
      if (!cancelled) setPalette({ rgb: null, accent: null });
    };
    img.src = artworkUrl;

    return () => {
      cancelled = true;
    };
  }, [artworkUrl]);

  return palette;
}
