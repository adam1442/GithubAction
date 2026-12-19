import { listCommands, runCommand, type Command } from './commands';
import { appStore } from './store';

interface Chord { ctrl: boolean; alt: boolean; shift: boolean; meta: boolean; key: string }

const KEY_ALIASES: Record<string, string> = { plus: '+', minus: '-', equal: '=', esc: 'escape', space: ' ' };
/** Physical key ↔ shifted character equivalences (US layout style) so `Alt+Shift+Minus` matches `_` too. */
const SHIFTED: Record<string, string[]> = { '-': ['-', '_'], '=': ['=', '+'], '+': ['+', '='], '/': ['/', '?'] };

export function parseShortcut(s: string): Chord {
  const parts = s.split('+').map((p) => p.trim().toLowerCase());
  const key = KEY_ALIASES[parts[parts.length - 1]] ?? parts[parts.length - 1];
  return { ctrl: parts.includes('ctrl'), alt: parts.includes('alt'), shift: parts.includes('shift'), meta: parts.includes('meta') || parts.includes('win'), key };
}

function keyMatches(c: Chord, e: KeyboardEvent): boolean {
  if (/^\d$/.test(c.key)) return e.code === `Digit${c.key}` || e.code === `Numpad${c.key}`; // Shift+digit changes e.key
  return (SHIFTED[c.key] ?? [c.key]).includes(e.key.toLowerCase());
}

function chordMatches(c: Chord, e: KeyboardEvent): boolean {
  if (e.ctrlKey !== c.ctrl || e.altKey !== c.alt || e.metaKey !== c.meta) return false;
  // '+' and '=' are shifted/unshifted variants of the same physical key — ignore shift for them.
  if (c.key !== '+' && c.key !== '=' && e.shiftKey !== c.shift) return false;
  return keyMatches(c, e);
}

/** Effective shortcuts: user override (settings.keybindings) or the command default. */
export function shortcutsFor(cmd: Command): string[] { return appStore.get().settings.keybindings[cmd.id] ?? cmd.shortcuts ?? []; }

let cache: { cmd: Command; chords: Chord[] }[] | null = null;

export function invalidateKeybindings(): void { cache = null; }

export function matchCommand(e: KeyboardEvent): Command | null {
  if (e.key === 'Control' || e.key === 'Shift' || e.key === 'Alt' || e.key === 'Meta') return null;
  cache ??= listCommands().filter((c) => shortcutsFor(c).length).map((cmd) => ({ cmd, chords: shortcutsFor(cmd).map(parseShortcut) }));
  for (const entry of cache) if (entry.chords.some((c) => chordMatches(c, e)) && (!entry.cmd.when || entry.cmd.when())) return entry.cmd;
  return null;
}

/** Runs the matching command for a key event. Returns true when the event was consumed by the app. */
export function dispatchKey(e: KeyboardEvent): boolean {
  const cmd = matchCommand(e);
  if (!cmd) return false;
  if (cmd.nativeKey) return true;
  e.preventDefault();
  e.stopPropagation();
  void runCommand(cmd.id);
  return true;
}

const CAP: Record<string, string> = { Plus: '+', Minus: '−', ArrowLeft: '←', ArrowRight: '→', ArrowUp: '↑', ArrowDown: '↓', PageUp: 'PgUp', PageDown: 'PgDn', Escape: 'Esc' };
/** Split a shortcut into keycap labels: `Alt+Shift+Plus` → ['Alt', 'Shift', '+']. */
export function keycaps(s: string): string[] { return s.split('+').map((p) => CAP[p.trim()] ?? p.trim()); }
export function formatShortcut(s: string): string { return keycaps(s).join('+'); }
export function shortcutOf(id: string): string | undefined { const c = listCommands().find((x) => x.id === id); return c ? shortcutsFor(c)[0] : undefined; }

/** Global handler: terminals route their own keys through xterm's custom key handler. */
export function installGlobalKeybindings(): () => void {
  const onKey = (e: KeyboardEvent) => {
    if (e.isComposing) return; // IME composition is never an app shortcut
    const t = e.target as Element | null;
    if (t?.closest?.('.xterm')) return;
    if (document.querySelector('[data-modal],[data-menu]')) return; // overlays own the keyboard
    if (t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement) {
      if (!(e.ctrlKey || e.altKey || e.metaKey) || (e.ctrlKey && !e.shiftKey && !e.altKey)) return; // plain typing / text editing keys
    }
    dispatchKey(e);
  };
  window.addEventListener('keydown', onKey, true);
  return () => window.removeEventListener('keydown', onKey, true);
}
