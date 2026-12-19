import type { ProfileDef } from '../backend/types';
import { findLeaf, type Leaf } from '../layout/paneTree';
import { activeTab } from '../layout/workspace';
import { cwdProfileKind, normalizeCwd, resolveSpawnCwd, wslDistroOf, type ParsedCwd } from '../terminal/cwd';
import { paneCwdInfo } from '../terminal/shellIntegration';
import { profileOrDefault } from './profiles';
import type { NewTabDirectory } from './settingsSchema';
import type { CwdSource, SpawnOrigin } from './startup';
import { appStore } from './store';

interface LeafMeta { origin: SpawnOrigin; cwdSource: CwdSource }
const meta = new Map<string, LeafMeta>();

/** Remembers why a pane exists (spawn log: origin / cwd_source). Entries are consumed by the pane's first spawn. */
export function markLeaves(leafIds: string[], origin: SpawnOrigin, cwdSource: CwdSource): void {
  for (const id of leafIds) meta.set(id, { origin, cwdSource });
}
export function takeLeafMeta(leafId: string): LeafMeta {
  const m = meta.get(leafId);
  meta.delete(leafId);
  return m ?? { origin: 'restore', cwdSource: 'osc' };
}

/** What we know about a pane's directory: the shell's own report first, then the path stored in the workspace. */
export function leafCwdInfo(leaf: Leaf): ParsedCwd | null {
  const live = paneCwdInfo(leaf.id);
  if (live) return live;
  if (!leaf.cwd) return null;
  const p = profileOrDefault(leaf.profileId);
  return normalizeCwd(leaf.cwd, { profileKind: cwdProfileKind(p), wslDistro: wslDistroOf(p.args) });
}

export function focusedLeaf(): Leaf | null {
  const tab = activeTab(appStore.get().workspace);
  return tab ? findLeaf(tab.root, tab.focusedPaneId) ?? null : null;
}

export interface NewTabCwd { cwd?: string; source: CwdSource; note?: string }

/** Directory for a new tab of `profile` according to `terminal.newTabDirectory` (or an explicit per-command override). */
export function cwdForNewTab(profile: ProfileDef, mode: NewTabDirectory = appStore.get().settings.newTabDirectory): NewTabCwd {
  if (mode === 'home') return { cwd: '~', source: 'home' };
  if (mode === 'profile') return { source: 'profile' };
  const leaf = focusedLeaf();
  const info = leaf ? leafCwdInfo(leaf) : null;
  const r = resolveSpawnCwd(info, { kind: cwdProfileKind(profile), name: profile.name, wslDistro: wslDistroOf(profile.args) });
  return r.cwd ? { cwd: r.cwd, source: 'osc' } : { source: 'profile', note: r.note };
}
