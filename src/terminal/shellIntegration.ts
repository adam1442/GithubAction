import type { IDisposable, Terminal } from '@xterm/xterm';
import { createStore } from '../app/store';
import { normalizeCwd, parseOsc7, parseOsc99, type CwdContext, type ParsedCwd } from './cwd';

/** Per-pane facts learned from the shell (OSC 7 / 9;9 / 133 / titles). Event-driven: nothing here ever polls. */
export interface PaneShell {
  cwd: string | null;
  cwdKind: 'win' | 'wsl';
  cwdDistro: string | undefined;
  lastExitCode: number | null;
  commandRunning: boolean;
  lastCommandDuration: number | null;
  title: string;
}

export const paneShell = createStore<Record<string, PaneShell>>({});

export interface PromptEvent { leafId: string; cwd: string | null }
export interface FinishedEvent extends PromptEvent { exitCode: number | null; durationMs: number | null }

const promptListeners = new Set<(e: PromptEvent) => void>();
const finishedListeners = new Set<(e: FinishedEvent) => void>();
export const onPromptReady = (cb: (e: PromptEvent) => void): (() => void) => { promptListeners.add(cb); return () => promptListeners.delete(cb); };
export const onCommandFinished = (cb: (e: FinishedEvent) => void): (() => void) => { finishedListeners.add(cb); return () => finishedListeners.delete(cb); };

const blank = (cwd: string | null): PaneShell => ({ cwd, cwdKind: 'win', cwdDistro: undefined, lastExitCode: null, commandRunning: false, lastCommandDuration: null, title: '' });

function patch(leafId: string, p: Partial<PaneShell>): void {
  const cur = paneShell.get()[leafId] ?? blank(null);
  const next = { ...cur, ...p };
  if ((Object.keys(p) as (keyof PaneShell)[]).every((k) => cur[k] === next[k])) return;
  paneShell.set({ [leafId]: next });
}

const cwdListeners = new Set<(leafId: string, cwd: string) => void>();
/** Fires only when a pane's directory actually changed. */
export const onPaneCwd = (cb: (leafId: string, cwd: string) => void): (() => void) => { cwdListeners.add(cb); return () => cwdListeners.delete(cb); };

function patchCwd(leafId: string, c: ParsedCwd): void {
  const cur = paneShell.get()[leafId];
  if (cur && cur.cwd === c.path && cur.cwdKind === c.kind && cur.cwdDistro === c.distro) return;
  patch(leafId, { cwd: c.path, cwdKind: c.kind, cwdDistro: c.distro });
  cwdListeners.forEach((cb) => cb(leafId, c.path));
}

export function setPaneCwd(leafId: string, cwd: string, ctx?: CwdContext): void {
  const c = normalizeCwd(cwd, ctx);
  if (c) patchCwd(leafId, c);
}
/** Kind + distro of the pane's directory (needed to translate it for a different shell). */
export function paneCwdInfo(leafId: string): ParsedCwd | null {
  const s = paneShell.get()[leafId];
  return s?.cwd ? { path: s.cwd, kind: s.cwdKind, distro: s.cwdDistro } : null;
}
/** The shell went away mid-command: never leave the spinner / typing guard stuck. */
export const clearRunning = (leafId: string): void => patch(leafId, { commandRunning: false });
/** Backend (Rust OSC 133 scanner / `pty_state`) corrects the running flag even when the page was throttled; never fires listeners. */
export function applyBackendRunning(leafId: string, running: boolean, exitCode: number | null, durationMs: number | null): void {
  patch(leafId, running ? { commandRunning: true } : { commandRunning: false, lastExitCode: exitCode, lastCommandDuration: durationMs });
}
/** Window titles come from the program: strip control characters, cap the length. */
export const cleanTitle = (t: string): string => t.replace(/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/g, ' ').trim().slice(0, 120);
export const paneCwd = (leafId: string): string | null => paneShell.get()[leafId]?.cwd ?? null;

/** `A` prompt start · `B` prompt end · `C` command executed · `D[;code]` command finished. */
export function parseOsc133(data: string): { kind: 'A' | 'B' | 'C' | 'D'; code: number | null } | null {
  const m = /^([ABCD])(?:;(-?\d+))?/.exec(data);
  return m ? { kind: m[1] as 'A' | 'B' | 'C' | 'D', code: m[2] === undefined ? null : Number(m[2]) } : null;
}

/** Registers the parser handlers on one xterm instance. Returns a disposable that also forgets the pane. */
export function attachShellIntegration(term: Terminal, leafId: string, initialCwd: string | null, ctx: CwdContext = {}): IDisposable {
  patch(leafId, { cwd: null });
  if (initialCwd) setPaneCwd(leafId, initialCwd, ctx);
  let startedAt = 0;
  const offs: IDisposable[] = [
    term.parser.registerOscHandler(7, (d) => { const p = parseOsc7(d, ctx); if (p) patchCwd(leafId, p); return true; }),
    term.parser.registerOscHandler(9, (d) => {
      const p = parseOsc99(d, ctx);
      if (p === null) return false; // other OSC 9 flavours (notifications) stay with xterm
      patchCwd(leafId, p);
      return true;
    }),
    term.parser.registerOscHandler(133, (d) => {
      const e = parseOsc133(d);
      if (!e) return false;
      if (e.kind === 'B') promptListeners.forEach((cb) => cb({ leafId, cwd: paneCwd(leafId) }));
      else if (e.kind === 'C') { startedAt = performance.now(); patch(leafId, { commandRunning: true }); }
      else if (e.kind === 'D') {
        const durationMs = startedAt ? Math.round(performance.now() - startedAt) : null;
        startedAt = 0;
        patch(leafId, { commandRunning: false, lastExitCode: e.code, lastCommandDuration: durationMs });
        finishedListeners.forEach((cb) => cb({ leafId, cwd: paneCwd(leafId), exitCode: e.code, durationMs }));
      }
      return true;
    }),
    term.onTitleChange((title) => patch(leafId, { title: cleanTitle(title) })),
  ];
  return {
    dispose() {
      offs.forEach((o) => o.dispose());
      const rest = { ...paneShell.get() };
      delete rest[leafId];
      paneShell.set({ ...rest });
    },
  };
}
