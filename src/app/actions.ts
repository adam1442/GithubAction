import type { Direction, Dir } from '../layout/paneTree';
import { activateTab, activeTab, addTab, closeOthers, closeTab, closeToRight, colorTab, createTab, duplicateTab, equalizeTab, moveTab, renameTab, resizeFocused, toggleZoom, type Tab, type Workspace } from '../layout/workspace';
import { leaves, neighbor } from '../layout/paneTree';
import { toast } from '../ui/Toasts';
import { cwdForNewTab, leafCwdInfo, markLeaves } from './spawnCwd';
import type { CwdSource, SpawnOrigin } from './startup';
import type { NewTabDirectory } from './settingsSchema';
import { focusPane } from '../layout/workspace';
import { getController } from './controller';
import { profileOrDefault } from './profiles';
import { appStore } from './store';
import { uiStore } from './ui';

const ws = (): Workspace => appStore.get().workspace;

function setWs(fn: (w: Workspace) => Workspace): void {
  const cur = ws();
  const next = fn(cur);
  if (next !== cur) appStore.set({ workspace: next });
  if (!ws().tabs.length) void getController().backend.window.close(); // last tab closed → window closes
}

export const currentTab = (): Tab | undefined => activeTab(ws());

export interface NewTabOptions { origin?: SpawnOrigin; directory?: NewTabDirectory }

/** An explicit `cwd` (Explorer / CLI request) always wins; otherwise `terminal.newTabDirectory` decides. */
export function newTab(profileId?: string, cwd?: string, o: NewTabOptions = {}): void {
  const p = profileOrDefault(profileId ?? appStore.get().defaultProfileId);
  let dir = cwd;
  let source: CwdSource = 'request';
  if (dir === undefined) {
    const r = cwdForNewTab(p, o.directory);
    dir = r.cwd;
    source = r.source;
    if (r.note) toast(r.note, 'info', { duration: 4200 });
  }
  const tab = createTab(p.id, dir);
  markLeaves([tab.focusedPaneId], o.origin ?? 'new-tab', source);
  setWs((w) => addTab(w, tab));
}
export function closeTabById(id: string): void { setWs((w) => closeTab(w, id)); }
export function closeOtherTabs(id: string): void { setWs((w) => closeOthers(w, id)); }
export function closeTabsToRight(id: string): void { setWs((w) => closeToRight(w, id)); }
export function duplicateTabById(id: string): void {
  const before = new Set(ws().tabs.map((t) => t.id));
  setWs((w) => duplicateTab(w, id, (leafId) => {
    const leaf = w.tabs.flatMap((t) => leaves(t.root)).find((l) => l.id === leafId);
    return leaf ? leafCwdInfo(leaf)?.path : undefined;
  }));
  const copy = ws().tabs.find((t) => !before.has(t.id));
  if (copy) markLeaves(leaves(copy.root).map((l) => l.id), 'duplicate', 'osc');
}
export function activateTabById(id: string): void { setWs((w) => activateTab(w, id)); }
export function reorderTab(from: number, to: number): void { setWs((w) => moveTab(w, from, to)); }
export function moveTabBy(id: string, delta: number): void {
  const i = ws().tabs.findIndex((t) => t.id === id);
  if (i >= 0) reorderTab(i, Math.max(0, Math.min(ws().tabs.length - 1, i + delta)));
}
export function renameTabTo(id: string, name: string): void { setWs((w) => renameTab(w, id, name)); }
export function colorTabTo(id: string, color: string | null): void { setWs((w) => colorTab(w, id, color)); }
export function startRename(id: string): void { uiStore.set({ renamingTabId: id }); }

export function activateRelative(delta: number): void {
  const { tabs, activeTabId } = ws();
  if (tabs.length < 2) return;
  const i = tabs.findIndex((t) => t.id === activeTabId);
  activateTabById(tabs[(i + delta + tabs.length) % tabs.length].id);
}
/** 1-based; 9 jumps to the last tab (browser convention). */
export function activateIndex(n: number): void {
  const { tabs } = ws();
  const t = n >= 9 ? tabs[tabs.length - 1] : tabs[n - 1];
  if (t) activateTabById(t.id);
}

export function splitFocused(dir: Dir | 'auto', tabId?: string): void {
  const tab = tabId ? ws().tabs.find((t) => t.id === tabId) : currentTab();
  if (!tab) return;
  if (tab.id !== ws().activeTabId) activateTabById(tab.id);
  getController().split(tab.id, tab.focusedPaneId, dir);
}
export function closeFocusedPane(): void {
  const t = currentTab();
  if (t) getController().closePane(t.id, t.focusedPaneId);
}
export function focusDirection(d: Direction): void {
  const t = currentTab();
  if (!t || t.zoomedPaneId) return;
  const id = neighbor(t.root, t.focusedPaneId, d);
  if (id) setWs((w) => focusPane(w, t.id, id));
}
export function resizeDirection(d: Direction): void {
  const t = currentTab();
  if (t && !t.zoomedPaneId) setWs((w) => resizeFocused(w, t.id, d));
}
export function toggleFocusedZoom(): void {
  const t = currentTab();
  if (t) setWs((w) => toggleZoom(w, t.id));
}
export function equalizeActive(): void {
  const t = currentTab();
  if (t) setWs((w) => equalizeTab(w, t.id));
}
