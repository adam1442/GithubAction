import { createStore } from '../app/store';
import { getBackend } from '../backend';

export interface DiffTarget {
  cwd: string;
  path: string;
  /** Worktree diffs: staged (HEAD → index) or not (index → worktree). Untracked files diff against /dev/null. */
  staged: boolean;
  untracked?: boolean;
  /** History diffs: a commit hash (then `path` selects one file of the patch, '' = all). */
  commit?: string;
  title?: string;
}

export interface GitUiState {
  open: boolean;
  width: number;
  tab: 'changes' | 'history';
  diff: DiffTarget | null;
  branchAnchor: { x: number; y: number } | null;
  /** Incremented to ask the commit box to take focus. */
  commitFocus: number;
}

export const MIN_PANEL = 300;
export const MAX_PANEL = 640;
export const gitUi = createStore<GitUiState>({ open: false, width: 340, tab: 'changes', diff: null, branchAnchor: null, commitFocus: 0 });

const KEY = 'git.ui';
export async function loadGitUi(): Promise<void> {
  try {
    const raw = await getBackend().storage.load(KEY);
    const v = raw ? (JSON.parse(raw) as { width?: number; tab?: string }) : null;
    if (v && typeof v.width === 'number') gitUi.set({ width: Math.min(MAX_PANEL, Math.max(MIN_PANEL, v.width)) });
  } catch { /* corrupt value: keep defaults */ }
}
export function saveGitUi(): void {
  const { width } = gitUi.get();
  void getBackend().storage.save(KEY, JSON.stringify({ width })).catch(() => undefined);
}
export const openPanel = (tab?: GitUiState['tab']): void => gitUi.set({ open: true, ...(tab ? { tab } : {}) });
export const togglePanel = (): void => gitUi.set({ open: !gitUi.get().open });
export const openDiff = (diff: DiffTarget): void => gitUi.set({ diff });
export const closeDiff = (): void => gitUi.set({ diff: null });
