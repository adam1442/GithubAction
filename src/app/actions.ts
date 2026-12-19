import type { Direction, Dir } from '../layout/paneTree';
import { activateTab, activeTab, addTab, closeOthers, closeTab, closeToRight, colorTab, createTab, duplicateTab, equalizeTab, moveTab, renameTab, resizeFocused, toggleZoom, type Tab, type Workspace } from '../layout/workspace';
import { neighbor } from '../layout/paneTree';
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

export function newTab(profileId?: string, cwd?: string): void {
  const p = profileOrDefault(profileId ?? appStore.get().defaultProfileId);
  setWs((w) => addTab(w, createTab(p.id, cwd)));
}
export function closeTabById(id: string): void { setWs((w) => closeTab(w, id)); }
export function closeOtherTabs(id: string): void { setWs((w) => closeOthers(w, id)); }
export function closeTabsToRight(id: string): void { setWs((w) => closeToRight(w, id)); }
export function duplicateTabById(id: string): void { setWs((w) => duplicateTab(w, id)); }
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
