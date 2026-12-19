import type { IDisposable, Terminal } from '@xterm/xterm';
import { createStore } from '../app/store';

/** Per-pane facts learned from the shell (OSC 7 / 9;9 / 133 / titles). Event-driven: nothing here ever polls. */
export interface PaneShell {
  cwd: string | null;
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

const blank = (cwd: string | null): PaneShell => ({ cwd, lastExitCode: null, commandRunning: false, lastCommandDuration: null, title: '' });

function patch(leafId: string, p: Partial<PaneShell>): void {
  const cur = paneShell.get()[leafId] ?? blank(null);
  const next = { ...cur, ...p };
  if ((Object.keys(p) as (keyof PaneShell)[]).every((k) => cur[k] === next[k])) return;
  paneShell.set({ [leafId]: next });
}

export function setPaneCwd(leafId: string, cwd: string): void { patch(leafId, { cwd }); }
/** The shell went away mid-command: never leave the spinner / typing guard stuck. */
export const clearRunning = (leafId: string): void => patch(leafId, { commandRunning: false });
export const paneCwd = (leafId: string): string | null => paneShell.get()[leafId]?.cwd ?? null;

/** `file://host/C:/Users/me/My%20Dir` → `C:\Users\me\My Dir`; `file://host/home/me` → `/home/me`. */
export function parseOsc7(data: string): string | null {
  const m = /^file:\/\/[^/]*(\/.*)$/i.exec(data.trim());
  if (!m) return null;
  let path: string;
  try { path = decodeURIComponent(m[1]); } catch { path = m[1]; }
  const drive = /^\/([A-Za-z]:)(\/.*)?$/.exec(path);
  return drive ? (drive[1] + (drive[2] ?? '\\')).replace(/\//g, '\\') : path;
}

/** OSC 9;9;<path> (ConEmu / Windows Terminal). The path may be quoted. */
export function parseOsc99(data: string): string | null {
  const m = /^9;(.+)$/.exec(data);
  if (!m) return null;
  const p = m[1].trim().replace(/^"(.*)"$/, '$1');
  return p || null;
}

/** `A` prompt start · `B` prompt end · `C` command executed · `D[;code]` command finished. */
export function parseOsc133(data: string): { kind: 'A' | 'B' | 'C' | 'D'; code: number | null } | null {
  const m = /^([ABCD])(?:;(-?\d+))?/.exec(data);
  return m ? { kind: m[1] as 'A' | 'B' | 'C' | 'D', code: m[2] === undefined ? null : Number(m[2]) } : null;
}

/** Registers the parser handlers on one xterm instance. Returns a disposable that also forgets the pane. */
export function attachShellIntegration(term: Terminal, leafId: string, initialCwd: string | null): IDisposable {
  patch(leafId, { cwd: initialCwd });
  let startedAt = 0;
  const offs: IDisposable[] = [
    term.parser.registerOscHandler(7, (d) => { const p = parseOsc7(d); if (p) patch(leafId, { cwd: p }); return true; }),
    term.parser.registerOscHandler(9, (d) => {
      const p = parseOsc99(d);
      if (p === null) return false; // other OSC 9 flavours (notifications) stay with xterm
      patch(leafId, { cwd: p });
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
    term.onTitleChange((title) => patch(leafId, { title })),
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
