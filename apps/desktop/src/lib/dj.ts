export type DjScene = "rgb" | "gold" | "crimson" | "lime" | "sunset";

export interface DjSceneMeta {
  id: DjScene;
  label: string;
  desc: string;
  /** RGB triplets (0..255) for canvas lighting & spectrum gradients */
  primary: [number, number, number];
  secondary: [number, number, number];
  accent: [number, number, number];
  swatch: string;
  borderGlow: string;
  rainbow?: boolean;
}

export const DJ_SCENES: Record<DjScene, DjSceneMeta> = {
  rgb: {
    id: "rgb",
    label: "Full RGB Flow",
    desc: "Smooth continuous RGB edge strip",
    primary: [255, 45, 85],
    secondary: [255, 190, 0],
    accent: [48, 220, 100],
    swatch: "linear-gradient(135deg, #ff2d20 0%, #ff9f0a 24%, #ffd60a 44%, #30d158 66%, #0a84ff 86%, #ff2d55 100%)",
    borderGlow: "rgba(255, 122, 0, 0.62)",
    rainbow: true,
  },
  gold: {
    id: "gold",
    label: "Vegas Gold",
    desc: "Warm tungsten amber & gold",
    primary: [255, 149, 0],
    secondary: [255, 214, 10],
    accent: [255, 240, 200],
    swatch: "linear-gradient(135deg, #ff7a00 0%, #ffb800 55%, #fff0c8 100%)",
    borderGlow: "rgba(255, 168, 0, 0.6)",
  },
  crimson: {
    id: "crimson",
    label: "Red Room",
    desc: "Berlin club scarlet & ember",
    primary: [255, 45, 32],
    secondary: [204, 16, 36],
    accent: [255, 120, 32],
    swatch: "linear-gradient(135deg, #ff2d20 0%, #c80e24 55%, #ff7820 100%)",
    borderGlow: "rgba(255, 48, 32, 0.65)",
  },
  lime: {
    id: "lime",
    label: "Acid Lime",
    desc: "Warehouse laser green & neon",
    primary: [48, 209, 88],
    secondary: [180, 255, 0],
    accent: [240, 255, 220],
    swatch: "linear-gradient(135deg, #28c840 0%, #b4ff00 60%, #f0ffdc 100%)",
    borderGlow: "rgba(72, 232, 92, 0.6)",
  },
  sunset: {
    id: "sunset",
    label: "Ibiza Heat",
    desc: "Coral red, tangerine & warm sun",
    primary: [255, 72, 48],
    secondary: [255, 136, 0],
    accent: [255, 216, 56],
    swatch: "linear-gradient(135deg, #ff4830 0%, #ff8800 55%, #ffd838 100%)",
    borderGlow: "rgba(255, 102, 36, 0.62)",
  },
};

export const DJ_SCENE_LIST: DjSceneMeta[] = [
  DJ_SCENES.rgb,
  DJ_SCENES.gold,
  DJ_SCENES.crimson,
  DJ_SCENES.lime,
  DJ_SCENES.sunset,
];

export const rgba = (rgb: [number, number, number], alpha: number) =>
  `rgba(${rgb[0]}, ${rgb[1]}, ${rgb[2]}, ${Math.max(0, Math.min(1, alpha)).toFixed(3)})`;

/** Convert hue (0..360) at full saturation/brightness to an RGB triplet. */
export function hslToRgb(hDeg: number, s = 1, l = 0.52): [number, number, number] {
  const h = ((hDeg % 360) + 360) % 360;
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  let r = 0, g = 0, b = 0;
  if (h < 60) [r, g, b] = [c, x, 0];
  else if (h < 120) [r, g, b] = [x, c, 0];
  else if (h < 180) [r, g, b] = [0, c, x];
  else if (h < 240) [r, g, b] = [0, x, c];
  else if (h < 300) [r, g, b] = [x, 0, c];
  else [r, g, b] = [c, 0, x];
  return [
    Math.round((r + m) * 255),
    Math.round((g + m) * 255),
    Math.round((b + m) * 255),
  ];
}

/** Beat kick pulse (0..1) locked to BPM + anchor timestamp. */
export function beatEnvelope(nowMs: number, bpm: number, originMs: number): number {
  const beatMs = 60000 / Math.max(60, Math.min(200, bpm));
  const phase = (((nowMs - originMs) % beatMs) + beatMs) % beatMs;
  const norm = phase / beatMs;
  return Math.exp(-norm * 4.8);
}
