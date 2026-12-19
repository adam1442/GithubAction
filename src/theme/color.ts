/** Small colour toolkit (no dependencies): parsing, mixing, contrast, HSV/HSL conversion. */
export type RGBA = [number, number, number, number];

const clamp = (v: number, lo = 0, hi = 1): number => Math.min(hi, Math.max(lo, v));
const h2 = (n: number): string => Math.round(clamp(n, 0, 255)).toString(16).padStart(2, '0');

/** Parses #rgb, #rrggbb, #rrggbbaa, rgb()/rgba(). Returns null when invalid. */
export function parseColor(input: string): RGBA | null {
  const s = input.trim().toLowerCase();
  let m = /^#([0-9a-f]{3,4})$/.exec(s);
  if (m) {
    const v = m[1].split('').map((c) => parseInt(c + c, 16));
    return [v[0], v[1], v[2], v[3] === undefined ? 1 : v[3] / 255];
  }
  m = /^#([0-9a-f]{6})([0-9a-f]{2})?$/.exec(s);
  if (m) return [parseInt(m[1].slice(0, 2), 16), parseInt(m[1].slice(2, 4), 16), parseInt(m[1].slice(4, 6), 16), m[2] ? parseInt(m[2], 16) / 255 : 1];
  m = /^rgba?\(\s*([\d.]+)[\s,]+([\d.]+)[\s,]+([\d.]+)(?:[\s,/]+([\d.]+%?))?\s*\)$/.exec(s);
  if (m) {
    const a = m[4] === undefined ? 1 : m[4].endsWith('%') ? parseFloat(m[4]) / 100 : parseFloat(m[4]);
    return [clamp(+m[1], 0, 255), clamp(+m[2], 0, 255), clamp(+m[3], 0, 255), clamp(a)];
  }
  return null;
}

export const isColor = (s: string): boolean => parseColor(s) !== null;
export const toHex = (c: RGBA | [number, number, number]): string => `#${h2(c[0])}${h2(c[1])}${h2(c[2])}`;
/** Normalises any CSS colour to #rrggbb (alpha dropped). Falls back to `fallback`. */
export function hex6(input: string, fallback = '#000000'): string {
  const c = parseColor(input);
  return c ? toHex(c) : fallback;
}

export function mix(a: string, b: string, t: number): string {
  const x = parseColor(a) ?? [0, 0, 0, 1];
  const y = parseColor(b) ?? [0, 0, 0, 1];
  return toHex([x[0] + (y[0] - x[0]) * t, x[1] + (y[1] - x[1]) * t, x[2] + (y[2] - x[2]) * t]);
}

export function rgba(color: string, alpha: number): string {
  const c = parseColor(color) ?? [0, 0, 0, 1];
  return `rgba(${Math.round(c[0])}, ${Math.round(c[1])}, ${Math.round(c[2])}, ${+alpha.toFixed(3)})`;
}

export function luminance(color: string): number {
  const c = parseColor(color) ?? [0, 0, 0, 1];
  const f = (v: number): number => { const s = v / 255; return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4; };
  return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]);
}

export function contrast(a: string, b: string): number {
  const la = luminance(a);
  const lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

export function rgbToHsv(r: number, g: number, b: number): [number, number, number] {
  r /= 255; g /= 255; b /= 255;
  const mx = Math.max(r, g, b);
  const d = mx - Math.min(r, g, b);
  let h = 0;
  if (d) {
    if (mx === r) h = ((g - b) / d) % 6;
    else if (mx === g) h = (b - r) / d + 2;
    else h = (r - g) / d + 4;
    h *= 60;
    if (h < 0) h += 360;
  }
  return [h, mx ? d / mx : 0, mx];
}

export function hsvToRgb(h: number, s: number, v: number): [number, number, number] {
  const f = (n: number): number => { const k = (n + h / 60) % 6; return (v - v * s * Math.max(0, Math.min(k, 4 - k, 1))) * 255; };
  return [f(5), f(3), f(1)];
}

export function hexToHsv(hex: string): [number, number, number] {
  const c = parseColor(hex) ?? [0, 0, 0, 1];
  return rgbToHsv(c[0], c[1], c[2]);
}
export const hsvToHex = (h: number, s: number, v: number): string => toHex(hsvToRgb(h, s, v));

/** Boosts HSL saturation by `amount` (0.1 = +10 %), keeping lightness. Pure and reversible (original stays in the theme). */
export function boostSaturation(hex: string, amount: number): string {
  const c = parseColor(hex);
  if (!c) return hex;
  const r = c[0] / 255, g = c[1] / 255, b = c[2] / 255;
  const mx = Math.max(r, g, b), mn = Math.min(r, g, b);
  const l = (mx + mn) / 2;
  const d = mx - mn;
  if (!d) return hex;
  let s = d / (1 - Math.abs(2 * l - 1));
  let h: number;
  if (mx === r) h = ((g - b) / d) % 6; else if (mx === g) h = (b - r) / d + 2; else h = (r - g) / d + 4;
  h *= 60;
  if (h < 0) h += 360;
  s = clamp(s * (1 + amount));
  const k = (1 - Math.abs(2 * l - 1)) * s;
  const x = k * (1 - Math.abs(((h / 60) % 2) - 1));
  const m0 = l - k / 2;
  const [r1, g1, b1] = h < 60 ? [k, x, 0] : h < 120 ? [x, k, 0] : h < 180 ? [0, k, x] : h < 240 ? [0, x, k] : h < 300 ? [x, 0, k] : [k, 0, x];
  return toHex([(r1 + m0) * 255, (g1 + m0) * 255, (b1 + m0) * 255]);
}

/** Ensures `fg` reaches `min` contrast against `bg` by moving lightness toward white/black. */
export function ensureContrast(fg: string, bg: string, min: number): string {
  if (contrast(fg, bg) >= min) return fg;
  const target = luminance(bg) > 0.4 ? '#000000' : '#ffffff';
  for (let t = 0.05; t <= 1; t += 0.05) { const c = mix(fg, target, t); if (contrast(c, bg) >= min) return c; }
  return target;
}

/** Nudges `fg` until it reaches `min`:1 against EVERY background in `bgs` (UI secondary text must stay ≥ 4.5:1 on all surfaces). */
export function readableOn(fg: string, bgs: string[], min = 4.5): string {
  return bgs.reduce((c, bg) => ensureContrast(c, bg, min), fg);
}
