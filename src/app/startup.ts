import { addTab, createTab, emptyWorkspace, type Workspace } from '../layout/workspace';
import type { Settings } from './settingsSchema';

export interface StartupRequest { cwd?: string; profileId?: string }
export interface SavedSession { ws: Workspace; scrollback: Record<string, string> }
export type StartupKind = 'clean' | 'restore' | 'openRequest';
export type SpawnOrigin = 'restore' | 'default' | 'new-tab' | 'split' | 'duplicate' | 'open-request' | 'cli' | 'recovery';
export type CwdSource = 'osc' | 'pty_cwd' | 'profile' | 'home' | 'request' | 'fallback';

export interface StartupDecision {
  kind: StartupKind;
  workspace: Workspace;
  /** Only ever set in restore mode (and only when the setting asks for it). */
  scrollback: Record<string, string> | null;
  /** Leaf id → why it exists; consumed by the spawn log. */
  created: { leafId: string; origin: SpawnOrigin; cwdSource: CwdSource }[];
  /** True when the stored workspace must be replaced by the new session instead of being kept. */
  discardSaved: boolean;
}

export interface StartupInput {
  settings: Pick<Settings, 'startupMode' | 'restoreScrollback' | 'startDirectory'>;
  saved: SavedSession | null;
  openRequest: StartupRequest | null;
  defaultProfileId: string;
  resolveProfileId?: (wanted?: string) => string;
}

/**
 * The single place that decides which tabs exist at startup. Pure: settings must already be loaded.
 * clean → exactly one tab (saved workspace and scrollback are ignored); restore → previous tabs;
 * an open request (Explorer / CLI `--cwd`) → one tab in that directory (clean) or restored tabs + that tab (restore).
 */
export function decideStartupWorkspace(i: StartupInput): StartupDecision {
  const restoreMode = i.settings.startupMode === 'restore';
  const saved = restoreMode ? i.saved : null;
  const created: StartupDecision['created'] = [];
  let workspace: Workspace = saved && saved.ws.tabs.length ? saved.ws : emptyWorkspace;
  const add = (profileId: string, cwd: string | undefined, origin: SpawnOrigin, cwdSource: CwdSource): void => {
    const tab = createTab(profileId, cwd);
    workspace = addTab(workspace, tab);
    created.push({ leafId: tab.focusedPaneId, origin, cwdSource });
  };
  const req = i.openRequest && (i.openRequest.cwd?.trim() || i.openRequest.profileId?.trim()) ? i.openRequest : null;
  const resolve = i.resolveProfileId ?? ((w?: string) => w || i.defaultProfileId);
  if (req) add(resolve(req.profileId), req.cwd?.trim() || undefined, 'cli', req.cwd?.trim() ? 'request' : 'profile');
  else if (!workspace.tabs.length) {
    const dir = i.settings.startDirectory.trim();
    add(i.defaultProfileId, dir || undefined, 'default', dir ? 'profile' : 'home');
  }
  return {
    kind: req ? 'openRequest' : restoreMode ? 'restore' : 'clean',
    workspace,
    scrollback: saved && i.settings.restoreScrollback ? saved.scrollback : null,
    created,
    discardSaved: !restoreMode,
  };
}
