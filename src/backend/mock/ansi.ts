/** ANSI / truecolor helpers and cell-width maths for the fake shell. */
export const ESC = '\x1b';
export const CSI = '\x1b[';
export const RESET = '\x1b[0m';
export const BOLD = '\x1b[1m';
export const DIM = '\x1b[2m';
export const ITALIC = '\x1b[3m';
export const UNDERLINE = '\x1b[4m';
export const INVERSE = '\x1b[7m';
export const STRIKE = '\x1b[9m';

export type RGB = [number, number, number];

export const palette = {
  violet: '#7c5cff', cyan: '#5ce1e6', pink: '#ff7ac6', red: '#ff6b81', green: '#7ee787',
  yellow: '#ffd479', blue: '#6ea8ff', magenta: '#c792ff', orange: '#ff9a62', text: '#d6dcf5',
  dim: '#7a83a8', faint: '#4b5276', ink: '#0c0e16', panel: '#1b1e2e', panel2: '#2b3358',
} as const;

export function hex(h: string): RGB {
  const v = h.replace('#', '');
  return [parseInt(v.slice(0, 2), 16), parseInt(v.slice(2, 4), 16), parseInt(v.slice(4, 6), 16)];
}
const toRgb = (c: RGB | string): RGB => (typeof c === 'string' ? hex(c) : c);

export const fg = (c: RGB | string): string => { const [r, g, b] = toRgb(c); return `\x1b[38;2;${r};${g};${b}m`; };
export const bg = (c: RGB | string): string => { const [r, g, b] = toRgb(c); return `\x1b[48;2;${r};${g};${b}m`; };

/** Colour text and reset afterwards. `extra` may hold attributes such as BOLD. */
export const c = (color: RGB | string, text: string, extra = ''): string => `${extra}${fg(color)}${text}${RESET}`;
export const dim = (text: string): string => `${DIM}${text}${RESET}`;
export const bold = (text: string): string => `${BOLD}${text}${RESET}`;

export const lerp = (a: number, b: number, t: number): number => a + (b - a) * t;

export function sampleStops(stops: RGB[], t: number): RGB {
  const x = Math.min(Math.max(t, 0), 1) * (stops.length - 1);
  const i = Math.min(Math.floor(x), stops.length - 2);
  const f = x - i;
  const a = stops[i];
  const b = stops[i + 1];
  return [Math.round(lerp(a[0], b[0], f)), Math.round(lerp(a[1], b[1], f)), Math.round(lerp(a[2], b[2], f))];
}

export const AURORA: RGB[] = [hex(palette.violet), hex(palette.cyan), hex(palette.pink)];

export function gradientText(text: string, stops: RGB[] = AURORA, extra = ''): string {
  const chars = Array.from(text);
  const n = Math.max(chars.length - 1, 1);
  return extra + chars.map((ch, i) => (ch === ' ' ? ch : fg(sampleStops(stops, i / n)) + ch)).join('') + RESET;
}

export function hslToRgb(h: number, s: number, l: number): RGB {
  const k = (n: number) => (n + h / 30) % 12;
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => l - a * Math.max(-1, Math.min(k(n) - 3, Math.min(9 - k(n), 1)));
  return [Math.round(f(0) * 255), Math.round(f(8) * 255), Math.round(f(4) * 255)];
}

const ANSI_RE = /\x1b\[[0-9;:?<>]*[ -/]*[@-~]|\x1b\][^\x07]*\x07/g;
export const stripAnsi = (s: string): string => s.replace(ANSI_RE, '');

const ZERO: [number, number][] = [
  [0x300, 0x36f], [0x483, 0x489], [0x591, 0x5bd], [0x610, 0x61a], [0x64b, 0x65f], [0x670, 0x670],
  [0x6d6, 0x6dc], [0x200b, 0x200f], [0x2028, 0x202e], [0x2060, 0x2064], [0xfe00, 0xfe0f], [0xfe20, 0xfe2f], [0xfeff, 0xfeff],
];
const WIDE: [number, number][] = [
  [0x1100, 0x115f], [0x231a, 0x231b], [0x23e9, 0x23ec], [0x26a1, 0x26a1], [0x2705, 0x2705], [0x2728, 0x2728],
  [0x274c, 0x274c], [0x2b50, 0x2b50], [0x2e80, 0x303e], [0x3041, 0x33ff], [0x3400, 0x4dbf], [0x4e00, 0x9fff],
  [0xa000, 0xa4cf], [0xac00, 0xd7a3], [0xf900, 0xfaff], [0xfe30, 0xfe6f], [0xff00, 0xff60], [0xffe0, 0xffe6],
  [0x1f300, 0x1f64f], [0x1f680, 0x1f6ff], [0x1f900, 0x1f9ff], [0x20000, 0x3fffd],
];
const inRanges = (cp: number, r: [number, number][]): boolean => r.some(([a, b]) => cp >= a && cp <= b);

export function cellWidth(cp: number): number {
  if (cp < 32 || (cp >= 0x7f && cp < 0xa0)) return 0;
  if (cp < 0x300) return 1;
  if (inRanges(cp, ZERO)) return 0;
  if (inRanges(cp, WIDE)) return 2;
  return 1;
}

export function strWidth(s: string): number {
  let w = 0;
  for (const ch of stripAnsi(s)) w += cellWidth(ch.codePointAt(0)!);
  return w;
}

export const padEndW = (s: string, width: number): string => s + ' '.repeat(Math.max(0, width - strWidth(s)));
export const padStartW = (s: string, width: number): string => ' '.repeat(Math.max(0, width - strWidth(s))) + s;

/** Move the cursor to an absolute 1-based position. */
export const at = (x: number, y: number): string => `\x1b[${y};${x}H`;
