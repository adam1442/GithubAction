import { HL_CATEGORIES, type HighlightSettings, type HlCategory } from '../app/settingsSchema';
import { boostSaturation, ensureContrast, hex6, mix } from '../theme/color';
import { effectiveAnsi } from '../theme/applyTheme';
import type { Theme } from '../theme/themes';

/** A coloured span in a line of text (UTF-16 indices). `key` indexes the palette. */
export interface Match { start: number; end: number; key: string }

interface Rule {
  cat: HlCategory;
  re: RegExp;
  /** Cheap pre-check; the regex only runs when it passes. */
  needs?: (t: string) => boolean;
  accept?: (m: string) => boolean;
  key?: (m: string) => string;
}

const DANGER = /\b(?:errors?|fail(?:ed|ure|ures|ing)?|fatal|exceptions?|denied|panic(?:ked)?|cannot|refused|aborted|unhandled|ERR!)\b|[✗✖]/gi;
const WARN = /\b(?:warn(?:ing|ings)?|deprecated|caution|skipped|obsolete)\b|⚠/gi;
const OK = /\b(?:success(?:ful(?:ly)?)?|succeeded|passed|done|ok|completed?|compiled|finished)\b|[✓✔]/gi;
const PATH_FILE = /(?<![\w./\\-])[\w@-]+\.(?:tsx?|jsx?|mjs|cjs|json|md|rs|go|py|toml|ya?ml|s?css|html|sh|c|cc|cpp|h|hpp|java|kt|swift|rb|php|lock|txt|log|env|sql|vue|svelte)(?::\d+(?::\d+)?)?(?![\w])/g;
const octets = (m: string): boolean => m.split(':')[0].split('.').every((o) => +o <= 255);
const httpKey = (m: string): string => (m[0] === '2' ? 'tone-success' : m[0] === '3' ? 'tone-info' : m[0] === '4' ? 'tone-warn' : m[0] === '5' ? 'tone-danger' : 'tone-info');

/** Priority order: earlier rules win overlapping ranges. Compiled once. */
const RULES: Rule[] = [
  { cat: 'urls', re: /\b(?:https?|ftp|wss?):\/\/[^\s<>"'`)\]}]*[^\s<>"'`)\]}.,;:!?]/g, needs: (t) => t.includes('://') },
  { cat: 'paths', re: /(?<![\w.:/\\-])(?:~|\.{1,2}|[A-Za-z]:)?[\\/](?:[\w.@+~-]+[\\/])*[\w.@+~-]+\/?(?::\d+(?::\d+)?)?/g, needs: (t) => t.includes('/') || t.includes('\\') },
  {
    cat: 'paths', re: /(?<![\w./\\@-])[\w@-][\w.@-]*(?:\/[\w.@-]+)+(?::\d+(?::\d+)?)?(?![\w])/g, needs: (t) => t.includes('/'),
    accept: (m) => /\.\w{1,8}(?::\d+(?::\d+)?)?$/.test(m) || m.split('/').length > 2 || /:\d+/.test(m),
  },
  { cat: 'paths', re: PATH_FILE, needs: (t) => t.includes('.') },
  { cat: 'timestamps', re: /\b\d{4}-\d{2}-\d{2}(?:[T ]\d{2}:\d{2}(?::\d{2}(?:[.,]\d+)?)?(?:Z|[+-]\d{2}:?\d{2})?)?\b|\b\d{2}:\d{2}:\d{2}(?:[.,]\d+)?\b/g, needs: (t) => t.includes(':') || t.includes('-') },
  { cat: 'errors', re: DANGER },
  { cat: 'warnings', re: WARN },
  { cat: 'success', re: OK },
  { cat: 'http', re: /(?<=HTTP\/[\d.]+\s)[1-5]\d\d(?!\d)|(?<=\b(?:GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS)\s+\S+\s+)[1-5]\d\d(?!\d)|(?<=\bstatus(?:\s+code)?[:=\s]+)[1-5]\d\d(?!\d)/gi, needs: (t) => /HTTP\/|GET |POST |PUT |PATCH |DELETE |HEAD |OPTIONS |status/i.test(t), key: httpKey },
  { cat: 'ips', re: /(?<![\w.])(?:\d{1,3}\.){3}\d{1,3}(?::\d{1,5})?(?![\w.])/g, needs: (t) => t.includes('.'), accept: octets },
  { cat: 'ips', re: /(?<![\w:])(?:[0-9a-f]{1,4}:){3,7}[0-9a-f]{1,4}(?![\w:])/gi, needs: (t) => t.includes(':') },
  { cat: 'hashes', re: /(?<![\w-])(?=[0-9a-f]*\d)(?=[0-9a-f]*[a-f])[0-9a-f]{7,40}(?![\w-])/g },
  { cat: 'numbers', re: /(?<![\w.])v?\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.]+)?(?![\w])/g, needs: (t) => t.includes('.') },
  { cat: 'jsonKeys', re: /"[^"\\\n]{1,80}"(?=\s*:)/g, needs: (t) => t.includes('"') },
  { cat: 'strings', re: /"(?:[^"\\\n]|\\.){1,160}"|(?<![\w])'(?:[^'\\\n]|\\.){1,160}'(?![\w])|`[^`\n]{1,160}`/g, needs: (t) => t.includes('"') || t.includes("'") || t.includes('`') },
  { cat: 'flags', re: /(?<=^|\s)--?[A-Za-z][\w-]*/g, needs: (t) => t.includes('-') },
  { cat: 'envVars', re: /\$[Ee]nv:\w+|\$\{?[A-Za-z_]\w*\}?|%[A-Z_][A-Z0-9_]*%/g, needs: (t) => t.includes('$') || t.includes('%') },
  { cat: 'numbers', re: /(?<![\w.#$/-])\d+(?:\.\d+)?(?:ms|µs|us|ns|s|m|h|kB|KB|MB|GB|KiB|MiB|GiB|B|%)?(?![\w.])/g },
  { cat: 'persian', re: /[\u0600-\u06FF\u0750-\u077F\uFB50-\uFDFF\uFE70-\uFEFF]+/g },
];

/** Finds colourable spans in one line. Pure (no DOM) so it can be benchmarked and unit-checked. */
export function scanText(text: string, on: Record<HlCategory, boolean>): Match[] {
  const n = text.length;
  if (n === 0) return [];
  if (on.diff) {
    const c = text.charCodeAt(0);
    if (n > 1 && (c === 43 || c === 45) && text[1] !== text[0] && !/^[+-]\s*$/.test(text)) return [{ start: 0, end: n, key: c === 43 ? 'tone-success' : 'tone-danger' }];
    if (c === 64 && text.startsWith('@@')) return [{ start: 0, end: n, key: 'tone-hunk' }];
  }
  const claimed = new Uint8Array(n);
  const out: Match[] = [];
  for (const r of RULES) {
    if (!on[r.cat] || (r.needs && !r.needs(text))) continue;
    r.re.lastIndex = 0;
    for (let m = r.re.exec(text); m; m = r.re.exec(text)) {
      const s = m.index;
      const e = s + m[0].length;
      if (e === s) { r.re.lastIndex++; continue; }
      if (r.accept && !r.accept(m[0])) continue;
      let free = true;
      for (let i = s; i < e; i++) if (claimed[i]) { free = false; break; }
      if (!free) continue;
      claimed.fill(1, s, e);
      out.push({ start: s, end: e, key: r.key ? r.key(m[0]) : r.cat });
    }
  }
  return out;
}

export type HlPalette = Record<string, string>;

/** Category colours derived from the active theme (ANSI palette + accent), tuned by intensity and user overrides. */
export function highlightPalette(theme: Theme, vibrant: boolean, hl: HighlightSettings): HlPalette {
  const a = effectiveAnsi(theme, vibrant);
  const bg = theme.terminal.background;
  const fg = theme.terminal.foreground;
  const dark = theme.type === 'dark';
  const pick = (i: number): string => (dark ? a[i + 8] : a[i]);
  const k = hl.intensity === 'subtle' ? 0.5 : hl.intensity === 'normal' ? 0.82 : 1;
  const tune = (c: string): string => ensureContrast(mix(fg, hl.intensity === 'vivid' ? boostSaturation(c, 0.12) : c, k), bg, 3.6);
  const red = pick(1), green = pick(2), yellow = pick(3), blue = pick(4), magenta = pick(5), cyan = pick(6);
  const base: Record<string, string> = {
    errors: red, warnings: yellow, success: green, urls: blue, paths: cyan,
    numbers: mix(yellow, red, 0.42), hashes: magenta, timestamps: mix(fg, bg, 0.3),
    ips: mix(cyan, blue, 0.5), strings: mix(green, yellow, 0.4), flags: mix(magenta, blue, 0.45),
    jsonKeys: mix(blue, cyan, 0.5), envVars: mix(yellow, magenta, 0.4), http: green, diff: green, persian: theme.accent.via ?? theme.accent.from,
    'tone-success': green, 'tone-warn': yellow, 'tone-danger': red, 'tone-info': blue, 'tone-hunk': magenta,
  };
  const out: HlPalette = {};
  for (const [key, c] of Object.entries(base)) out[key] = hex6(tune(c));
  for (const cat of HL_CATEGORIES) { const o = hl.colors[cat]; if (o) out[cat] = hex6(o); }
  if (hl.colors.errors) out['tone-danger'] = hex6(hl.colors.errors);
  if (hl.colors.warnings) out['tone-warn'] = hex6(hl.colors.warnings);
  if (hl.colors.success) out['tone-success'] = hex6(hl.colors.success);
  return out;
}
