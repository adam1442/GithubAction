import type { ITheme } from '@xterm/xterm';
import type { Settings } from '../app/settingsSchema';
import { boostSaturation, hex6, rgba, readableOn } from './color';
import type { Theme } from './themes';

export type FxLevel = 'full' | 'balanced' | 'minimal';
export type ThemeFlavor = Pick<Settings, 'vibrantAnsi' | 'cursorColor' | 'windowOpacity'>;

/** ANSI palette after the optional "Vibrant ANSI" boost (+10 % saturation, computed — the theme itself is never mutated). */
export function effectiveAnsi(t: Theme, vibrant: boolean): string[] {
  return vibrant ? t.terminal.ansi.map((c) => boostSaturation(c, 0.1)) : t.terminal.ansi;
}

/** Terminal background including window opacity (xterm renders #rrggbbaa with allowTransparency). */
export function terminalBackground(t: Theme, opacity: number): string {
  const base = hex6(t.terminal.background);
  return opacity >= 1 ? base : base + Math.round(opacity * 255).toString(16).padStart(2, '0');
}

export function toXtermTheme(t: Theme, f?: ThemeFlavor): ITheme {
  const { terminal: c } = t;
  const [black, red, green, yellow, blue, magenta, cyan, white, bBlack, bRed, bGreen, bYellow, bBlue, bMagenta, bCyan, bWhite] = effectiveAnsi(t, f?.vibrantAnsi ?? false);
  return {
    background: terminalBackground(t, f?.windowOpacity ?? 1), foreground: c.foreground, cursor: f?.cursorColor || c.cursor, cursorAccent: c.cursorAccent,
    selectionBackground: c.selectionBackground,
    black, red, green, yellow, blue, magenta, cyan, white,
    brightBlack: bBlack, brightRed: bRed, brightGreen: bGreen, brightYellow: bYellow,
    brightBlue: bBlue, brightMagenta: bMagenta, brightCyan: bCyan, brightWhite: bWhite,
  };
}

/** Maps a theme onto the CSS design tokens (single place that writes colour variables). */
export function applyChrome(t: Theme, s: Settings, fx: FxLevel): void {
  const r = document.documentElement.style;
  const u = t.ui;
  const dark = t.type === 'dark';
  const a = t.accent;
  const surfaces = [u.bg1, u.bg2, u.bg3];
  const stops = fx === 'minimal' ? `${a.from} 0%, ${a.from} 100%` : a.via ? `${a.from} 0%, ${a.via} 55%, ${a.to} 100%` : `${a.from} 0%, ${a.to} 100%`;
  const vars: Record<string, string> = {
    '--bg-0': u.bg0, '--bg-1': u.bg1, '--bg-2': u.bg2, '--bg-3': u.bg3,
    '--surface': u.surface, '--surface-hover': u.surfaceHover, '--surface-active': u.surfaceActive,
    '--glass': fx === 'minimal' ? u.bg2 : u.glass,
    '--border': u.border, '--border-strong': u.borderStrong,
    '--text-0': u.text0, '--text-1': u.text1, '--text-2': readableOn(u.text2, surfaces), '--text-3': readableOn(u.text3, surfaces),
    '--accent': u.accent, '--accent-2': u.accent2, '--accent-3': u.accent3,
    '--accent-gradient': `linear-gradient(110deg, ${stops})`,
    '--success': u.success, '--warn': u.warn, '--danger': u.danger, '--info': u.info,
    '--term-bg': terminalBackground(t, s.windowOpacity), '--term-fg': t.terminal.foreground,
    '--term-cursor': s.cursorColor || t.terminal.cursor,
    '--shadow-md': dark ? '0 6px 16px -4px rgba(0, 0, 0, 0.5), 0 2px 6px rgba(0, 0, 0, 0.3)' : '0 6px 16px -6px rgba(30, 36, 70, 0.22), 0 2px 6px rgba(30, 36, 70, 0.1)',
    '--shadow-lg': dark
      ? `0 30px 80px -12px rgba(0, 0, 0, 0.65), 0 12px 28px -8px rgba(0, 0, 0, 0.5), 0 0 0 1px ${rgba(t.terminal.foreground, 0.08)}`
      : `0 30px 70px -16px rgba(30, 36, 70, 0.3), 0 10px 24px -10px rgba(30, 36, 70, 0.18), 0 0 0 1px ${rgba(t.terminal.foreground, 0.1)}`,
  };
  for (const [k, v] of Object.entries(vars)) r.setProperty(k, v);
  r.colorScheme = t.type;
}
