/** Pure helpers for Persian / Arabic / Hebrew rows (no DOM): detection, paragraph direction, digit mapping, xterm colours. */
export type ParagraphMode = 'auto' | 'rtl' | 'ltr';
export type DigitMode = 'keep' | 'persian' | 'latin';

/** Strong right-to-left letters and their marks. Digits (U+0660–0669, U+06F0–06F9) are weak and deliberately excluded. */
const STRONG_RTL = /[\u0590-\u065F\u066A-\u06EF\u06FA-\u08FF\uFB1D-\uFDFF\uFE70-\uFEFF]/;
const LETTER = /\p{L}/u;

export const hasRtl = (text: string): boolean => STRONG_RTL.test(text);

export function isRtlChar(ch: string): boolean {
  return STRONG_RTL.test(ch);
}

export function isLtrLetter(ch: string): boolean {
  return !STRONG_RTL.test(ch) && LETTER.test(ch);
}

/** Direction of the first strong character (UAX #9 rules P2/P3), or null when the text has none. */
export function firstStrong(text: string): 'rtl' | 'ltr' | null {
  for (const ch of text) {
    if (STRONG_RTL.test(ch)) return 'rtl';
    if (LETTER.test(ch)) return 'ltr';
  }
  return null;
}

/** True when strictly more than half of the letters are right-to-left. */
export function majorityRtl(text: string): boolean {
  let rtl = 0;
  let other = 0;
  for (const ch of text) {
    if (STRONG_RTL.test(ch)) rtl++;
    else if (LETTER.test(ch)) other++;
  }
  return rtl > other;
}

export function paragraphDir(text: string, mode: ParagraphMode): 'rtl' | 'ltr' {
  if (mode === 'ltr') return 'ltr';
  if (mode === 'rtl' && majorityRtl(text)) return 'rtl';
  return firstStrong(text) ?? 'ltr';
}

const FA_DIGITS = '۰۱۲۳۴۵۶۷۸۹';

/** Display-only digit mapping (1:1 UTF-16 length, so cursor offsets stay valid). */
export function mapDigits(text: string, mode: DigitMode): string {
  if (mode === 'keep') return text;
  if (mode === 'persian') {
    return text.replace(/(?<![A-Za-z0-9_\-./\\:#])[0-9]+(?![A-Za-z_])/g, (m) => m.replace(/[0-9]/g, (d) => FA_DIGITS[Number(d)]));
  }
  return text.replace(/[\u06F0-\u06F9\u0660-\u0669]/g, (ch) => {
    const c = ch.charCodeAt(0);
    return String(c >= 0x6f0 ? c - 0x6f0 : c - 0x660);
  });
}

const CUBE = [0, 95, 135, 175, 215, 255];
const h2 = (n: number): string => n.toString(16).padStart(2, '0');

/** xterm 256-colour palette entries above the 16 theme colours. */
export function xtermPalette(i: number): string {
  if (i >= 232) { const v = 8 + (i - 232) * 10; return `#${h2(v)}${h2(v)}${h2(v)}`; }
  const n = i - 16;
  return `#${h2(CUBE[Math.floor(n / 36) % 6])}${h2(CUBE[Math.floor(n / 6) % 6])}${h2(CUBE[n % 6])}`;
}

export const rgbToCss = (n: number): string => `#${h2((n >> 16) & 255)}${h2((n >> 8) & 255)}${h2(n & 255)}`;

export const ANSI_KEYS = ['black', 'red', 'green', 'yellow', 'blue', 'magenta', 'cyan', 'white', 'brightBlack', 'brightRed', 'brightGreen', 'brightYellow', 'brightBlue', 'brightMagenta', 'brightCyan', 'brightWhite'] as const;
