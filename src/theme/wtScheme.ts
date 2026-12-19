import { isColor, luminance } from './color';
import { deriveUi, type Theme } from './themes';

/** Windows Terminal colour-scheme key ↔ ANSI index (WT calls magenta "purple"). */
const WT_KEYS = ['black', 'red', 'green', 'yellow', 'blue', 'purple', 'cyan', 'white', 'brightBlack', 'brightRed', 'brightGreen', 'brightYellow', 'brightBlue', 'brightPurple', 'brightCyan', 'brightWhite'] as const;

const slug = (s: string): string => s.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '') || 'theme';

/** Parses a Windows Terminal colour scheme (the object itself, or `{ schemes: [...] }`). */
export function parseWindowsTerminalScheme(text: string): { theme: Theme } | { error: string } {
  let raw: unknown;
  try { raw = JSON.parse(text.replace(/^\uFEFF/, '').replace(/^\s*\/\/.*$/gm, '')); } catch { return { error: 'That is not valid JSON.' }; }
  const o = (Array.isArray((raw as { schemes?: unknown })?.schemes) ? (raw as { schemes: unknown[] }).schemes[0] : raw) as Record<string, unknown> | null;
  if (!o || typeof o !== 'object') return { error: 'Expected a Windows Terminal colour scheme object.' };
  const pick = (k: string, alt?: string): string | null => {
    const v = o[k] ?? (alt ? o[alt] : undefined);
    return typeof v === 'string' && isColor(v) ? v : null;
  };
  const ansi: string[] = [];
  for (const k of WT_KEYS) {
    const v = pick(k, k.replace('Purple', 'Magenta').replace('purple', 'magenta'));
    if (!v) return { error: `Missing or invalid colour "${k}".` };
    ansi.push(v);
  }
  const background = pick('background');
  const foreground = pick('foreground');
  if (!background || !foreground) return { error: 'Missing "background" or "foreground".' };
  const name = typeof o.name === 'string' && o.name.trim() ? o.name.trim().slice(0, 60) : 'Imported theme';
  const type = luminance(background) > 0.4 ? 'light' : 'dark';
  const accent = { from: ansi[type === 'dark' ? 12 : 4], via: ansi[type === 'dark' ? 14 : 6], to: ansi[type === 'dark' ? 13 : 5] };
  const sel = pick('selectionBackground');
  const terminal = {
    background, foreground, cursor: pick('cursorColor') ?? foreground, cursorAccent: background,
    selectionBackground: sel ?? 'rgba(128, 128, 128, 0.35)', ansi,
  };
  return { theme: { id: `custom-${slug(name)}-${Date.now().toString(36)}`, name, type, terminal, accent, ui: deriveUi(type, terminal, accent), custom: true } };
}

export function exportWindowsTerminalScheme(t: Theme): string {
  const out: Record<string, string> = { name: t.name };
  WT_KEYS.forEach((k, i) => { out[k] = t.terminal.ansi[i]; });
  out.background = t.terminal.background;
  out.foreground = t.terminal.foreground;
  out.cursorColor = t.terminal.cursor;
  out.selectionBackground = t.terminal.selectionBackground;
  return JSON.stringify(out, null, 2);
}
