import { useEffect, useState } from 'preact/hooks';
import type { Tab } from '../layout/workspace';
import { appStore } from '../app/store';
import { paneShell } from '../terminal/shellIntegration';
import { activeCwd } from './gitActions';
import { EMPTY_SNAP, gitService, type GitSnap } from './gitService';

export function useGitSnap(cwd: string | null): GitSnap {
  const [snap, setSnap] = useState<GitSnap>(() => (cwd ? gitService.peek(cwd) : EMPTY_SNAP));
  useEffect(() => {
    if (!cwd) { setSnap(EMPTY_SNAP); return undefined; }
    setSnap(gitService.peek(cwd));
    return gitService.subscribe(cwd, setSnap);
  }, [cwd]);
  return snap;
}

/** cwd of the focused pane of the active tab. Re-evaluated on workspace and pane-shell changes (cd, tab switch, focus change). */
export function useActiveCwd(): string | null {
  const [cwd, setCwd] = useState<string | null>(() => activeCwd());
  useEffect(() => {
    const update = () => setCwd(activeCwd());
    update();
    const offs = [appStore.subscribe(update), paneShell.subscribe(update)];
    return () => offs.forEach((o) => o());
  }, []);
  return cwd;
}

/** cwd + "a command is running" for one tab (any pane). */
export function useTabShell(tab: Tab, leafIds: string[]): { cwd: string | null; running: boolean } {
  const [, tick] = useState(0);
  useEffect(() => paneShell.subscribe(() => tick((n) => n + 1)), []);
  const s = paneShell.get();
  return { cwd: s[tab.focusedPaneId]?.cwd ?? null, running: leafIds.some((id) => s[id]?.commandRunning) };
}
