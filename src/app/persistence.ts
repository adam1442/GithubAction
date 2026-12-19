import type { Backend } from '../backend/types';
import { parseWorkspace, toFile, type Workspace } from '../layout/workspace';
import { toast } from '../ui/Toasts';
import type { WorkspaceController } from './controller';
import { flushProfiles, getProfile } from './profiles';
import { appStore } from './store';

const SAVE_DELAY = 500;

/** Reads workspace.json. Corrupt data is backed up under `workspace.corrupt`, a toast is shown and null is returned. */
export async function restoreWorkspace(backend: Backend): Promise<{ ws: Workspace; scrollback: Record<string, string> } | null> {
  const raw = await backend.storage.load('workspace');
  if (!raw) return null;
  const { profiles, defaultProfileId } = appStore.get();
  const resolve = (id: string) => (getProfile(id) ? id : profiles.find((p) => p.id === defaultProfileId)?.id ?? profiles[0]?.id ?? id);
  try {
    const parsed = parseWorkspace(JSON.parse(raw), resolve);
    if (parsed) return parsed;
    if ((JSON.parse(raw) as { tabs?: unknown[] }).tabs?.length === 0) return null; // legitimately empty (window was closed)
  } catch { /* fall through to the corrupt path */ }
  await backend.storage.save('workspace.corrupt', raw);
  toast('Your saved session could not be read — starting fresh', 'warn', { duration: 4200 });
  return null;
}

/** Overwrites the stored workspace (clean startup: the previous session must never come back). No scrollback. */
export async function saveWorkspaceNow(backend: Backend, ws: Workspace): Promise<void> {
  await backend.storage.save('workspace', JSON.stringify(toFile(ws)));
}

/** Debounced (500 ms) save, armed only by actual changes; flushed on page hide. No timers while idle. */
export function installPersistence(backend: Backend, controller: WorkspaceController): void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const save = () => {
    timer = undefined;
    const s = appStore.get();
    const sb = s.settings.restoreScrollback ? controller.snapshotScrollback(500) : undefined;
    void backend.storage.save('workspace', JSON.stringify(toFile(s.workspace, sb)));
  };
  const flush = () => {
    if (timer !== undefined) { clearTimeout(timer); save(); }
    flushProfiles();
  };
  appStore.subscribe((s, p) => {
    if (s.workspace === p.workspace) return;
    clearTimeout(timer);
    timer = setTimeout(save, SAVE_DELAY);
  });
  window.addEventListener('pagehide', () => {
    clearTimeout(timer);
    save();
    flushProfiles();
  });
  document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'hidden') flush(); });
}
