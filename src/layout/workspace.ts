import { cloneTree, close, deserialize, equalize, findLeaf, leaves, makeLeaf, mapLeaf, move, parentOf, resize, resizeLeaf, split, swap, uid, type Dir, type Direction, type Edge, type Leaf, type Node } from './paneTree';

export interface Tab {
  id: string;
  /** Last automatic title (from OSC 0/2 of the focused pane). */
  title: string;
  customTitle?: string;
  color?: string;
  icon?: string;
  root: Node;
  focusedPaneId: string;
  zoomedPaneId?: string;
}
export interface Workspace { tabs: Tab[]; activeTabId: string }
export interface WorkspaceFile { version: 1; activeTabId: string; tabs: Tab[]; scrollback?: Record<string, string> }

export const emptyWorkspace: Workspace = { tabs: [], activeTabId: '' };

export function createTab(profileId: string, cwd?: string): Tab {
  const leaf = makeLeaf(profileId, cwd ? { cwd } : {});
  return { id: uid('t'), title: '', root: leaf, focusedPaneId: leaf.id };
}

export const getTab = (ws: Workspace, id: string): Tab | undefined => ws.tabs.find((t) => t.id === id);
export const activeTab = (ws: Workspace): Tab | undefined => getTab(ws, ws.activeTabId);

function patchTab(ws: Workspace, id: string, fn: (t: Tab) => Tab): Workspace {
  let changed = false;
  const tabs = ws.tabs.map((t) => {
    if (t.id !== id) return t;
    const n = fn(t);
    if (n !== t) changed = true;
    return n;
  });
  return changed ? { ...ws, tabs } : ws;
}

export function addTab(ws: Workspace, tab: Tab, index = ws.tabs.length): Workspace {
  const tabs = ws.tabs.slice();
  tabs.splice(Math.max(0, Math.min(index, tabs.length)), 0, tab);
  return { tabs, activeTabId: tab.id };
}

export function closeTab(ws: Workspace, id: string): Workspace {
  const idx = ws.tabs.findIndex((t) => t.id === id);
  if (idx < 0) return ws;
  const tabs = ws.tabs.filter((t) => t.id !== id);
  const activeTabId = id === ws.activeTabId ? (tabs[idx] ?? tabs[idx - 1])?.id ?? '' : ws.activeTabId;
  return { tabs, activeTabId };
}

export function closeOthers(ws: Workspace, id: string): Workspace {
  const keep = getTab(ws, id);
  return keep ? { tabs: [keep], activeTabId: id } : ws;
}

export function closeToRight(ws: Workspace, id: string): Workspace {
  const idx = ws.tabs.findIndex((t) => t.id === id);
  if (idx < 0 || idx === ws.tabs.length - 1) return ws;
  const tabs = ws.tabs.slice(0, idx + 1);
  return { tabs, activeTabId: tabs.some((t) => t.id === ws.activeTabId) ? ws.activeTabId : id };
}

export function activateTab(ws: Workspace, id: string): Workspace {
  return ws.activeTabId === id || !getTab(ws, id) ? ws : { ...ws, activeTabId: id };
}

export function moveTab(ws: Workspace, from: number, to: number): Workspace {
  if (from === to || from < 0 || to < 0 || from >= ws.tabs.length || to >= ws.tabs.length) return ws;
  const tabs = ws.tabs.slice();
  const [t] = tabs.splice(from, 1);
  tabs.splice(to, 0, t);
  return { ...ws, tabs };
}

export function renameTab(ws: Workspace, id: string, name: string): Workspace {
  const customTitle = name.trim().slice(0, 60) || undefined;
  return patchTab(ws, id, (t) => (t.customTitle === customTitle ? t : { ...t, customTitle }));
}

export function colorTab(ws: Workspace, id: string, color: string | null): Workspace {
  return patchTab(ws, id, (t) => ((t.color ?? null) === color ? t : { ...t, color: color ?? undefined }));
}

/** `cwdOf(sourceLeafId)` supplies each pane's live directory so the copy opens where the original is now. */
export function duplicateTab(ws: Workspace, id: string, cwdOf?: (sourceLeafId: string) => string | undefined): Workspace {
  const src = getTab(ws, id);
  if (!src) return ws;
  const cloned = cloneTree(src.root);
  const idMap = cloned.idMap;
  let root = cloned.root;
  if (cwdOf) {
    for (const [oldId, newId] of idMap) {
      const cwd = cwdOf(oldId);
      if (cwd) root = mapLeaf(root, newId, (l) => ({ ...l, cwd }));
    }
  }
  const copy: Tab = { ...src, id: uid('t'), root, focusedPaneId: idMap.get(src.focusedPaneId) ?? leaves(root)[0].id, zoomedPaneId: undefined };
  return addTab(ws, copy, ws.tabs.findIndex((t) => t.id === id) + 1);
}

export function splitPane(ws: Workspace, tabId: string, leafId: string, dir: Dir, fresh: Leaf, after = true): Workspace {
  return patchTab(ws, tabId, (t) => {
    const root = split(t.root, leafId, dir, fresh, after);
    return root === t.root ? t : { ...t, root, focusedPaneId: fresh.id, zoomedPaneId: undefined };
  });
}

export function closePane(ws: Workspace, tabId: string, leafId: string): Workspace {
  const tab = getTab(ws, tabId);
  if (!tab || !findLeaf(tab.root, leafId)) return ws;
  const root = close(tab.root, leafId);
  if (!root) return closeTab(ws, tabId);
  let focused = tab.focusedPaneId;
  if (focused === leafId) {
    const parent = parentOf(tab.root, leafId);
    const sib = parent ? (parent.a.id === leafId ? parent.b : parent.a) : root;
    const sl = leaves(sib);
    focused = (parent && parent.a.id === leafId ? sl[0] : sl[sl.length - 1]).id;
  }
  return patchTab(ws, tabId, (t) => ({ ...t, root, focusedPaneId: focused, zoomedPaneId: t.zoomedPaneId === leafId ? undefined : t.zoomedPaneId }));
}

export function focusPane(ws: Workspace, tabId: string, leafId: string): Workspace {
  return patchTab(ws, tabId, (t) => {
    const leaf = findLeaf(t.root, leafId);
    if (!leaf || t.focusedPaneId === leafId) return t;
    return { ...t, focusedPaneId: leafId, title: leaf.title ?? t.title };
  });
}

export function toggleZoom(ws: Workspace, tabId: string, leafId?: string): Workspace {
  return patchTab(ws, tabId, (t) => {
    if (t.zoomedPaneId) return { ...t, zoomedPaneId: undefined };
    const id = leafId ?? t.focusedPaneId;
    return leaves(t.root).length > 1 && findLeaf(t.root, id) ? { ...t, zoomedPaneId: id, focusedPaneId: id } : t;
  });
}

export function resizeSplit(ws: Workspace, tabId: string, splitId: string, ratio: number): Workspace {
  return patchTab(ws, tabId, (t) => { const root = resize(t.root, splitId, ratio); return root === t.root ? t : { ...t, root }; });
}

export function resizeFocused(ws: Workspace, tabId: string, dir: Direction, delta = 0.05): Workspace {
  return patchTab(ws, tabId, (t) => { const root = resizeLeaf(t.root, t.focusedPaneId, dir, delta); return root === t.root ? t : { ...t, root }; });
}

export function equalizeTab(ws: Workspace, tabId: string): Workspace {
  return patchTab(ws, tabId, (t) => ({ ...t, root: equalize(t.root) }));
}

export function swapPanes(ws: Workspace, tabId: string, a: string, b: string): Workspace {
  return patchTab(ws, tabId, (t) => { const root = swap(t.root, a, b); return root === t.root ? t : { ...t, root, focusedPaneId: a }; });
}

export function movePane(ws: Workspace, tabId: string, src: string, target: string, edge: Edge): Workspace {
  return patchTab(ws, tabId, (t) => { const root = move(t.root, src, target, edge); return root === t.root ? t : { ...t, root, focusedPaneId: src, zoomedPaneId: undefined }; });
}

export function setLeafTitle(ws: Workspace, tabId: string, leafId: string, title: string): Workspace {
  return patchTab(ws, tabId, (t) => {
    const leaf = findLeaf(t.root, leafId);
    if (!leaf || leaf.title === title) return t;
    return { ...t, root: mapLeaf(t.root, leafId, (l) => ({ ...l, title })), title: t.focusedPaneId === leafId ? title : t.title };
  });
}

export function setLeafCwd(ws: Workspace, tabId: string, leafId: string, cwd: string): Workspace {
  return patchTab(ws, tabId, (t) => {
    const leaf = findLeaf(t.root, leafId);
    return !leaf || leaf.cwd === cwd ? t : { ...t, root: mapLeaf(t.root, leafId, (l) => ({ ...l, cwd })) };
  });
}

export function toFile(ws: Workspace, scrollback?: Record<string, string>): WorkspaceFile {
  const file: WorkspaceFile = { version: 1, activeTabId: ws.activeTabId, tabs: ws.tabs };
  if (scrollback && Object.keys(scrollback).length) file.scrollback = scrollback;
  return file;
}

/** Validating parser for workspace.json. Returns null when the payload is unusable. */
export function parseWorkspace(raw: unknown, resolveProfile: (id: string) => string): { ws: Workspace; scrollback: Record<string, string> } | null {
  if (!raw || typeof raw !== 'object') return null;
  const o = raw as Record<string, unknown>;
  if (o.version !== 1 || !Array.isArray(o.tabs)) return null;
  const tabs: Tab[] = [];
  const ids = new Set<string>();
  for (const t of o.tabs as unknown[]) {
    if (!t || typeof t !== 'object') continue;
    const r = t as Record<string, unknown>;
    const root = deserialize(r.root, resolveProfile);
    if (!root) continue;
    const ls = leaves(root);
    const id = typeof r.id === 'string' && r.id && !ids.has(r.id) ? r.id : uid('t');
    ids.add(id);
    const focused = typeof r.focusedPaneId === 'string' && ls.some((l) => l.id === r.focusedPaneId) ? r.focusedPaneId : ls[0].id;
    const tab: Tab = { id, title: typeof r.title === 'string' ? r.title : '', root, focusedPaneId: focused };
    if (typeof r.customTitle === 'string' && r.customTitle) tab.customTitle = r.customTitle.slice(0, 60);
    if (typeof r.color === 'string' && /^#[0-9a-fA-F]{3,8}$/.test(r.color)) tab.color = r.color;
    if (typeof r.icon === 'string') tab.icon = r.icon;
    if (typeof r.zoomedPaneId === 'string' && ls.length > 1 && ls.some((l) => l.id === r.zoomedPaneId)) tab.zoomedPaneId = r.zoomedPaneId;
    tabs.push(tab);
  }
  if (!tabs.length) return null;
  const active = typeof o.activeTabId === 'string' && ids.has(o.activeTabId) ? o.activeTabId : tabs[0].id;
  const scrollback: Record<string, string> = {};
  if (o.scrollback && typeof o.scrollback === 'object') {
    for (const [k, v] of Object.entries(o.scrollback as Record<string, unknown>)) if (typeof v === 'string') scrollback[k] = v;
  }
  return { ws: { tabs, activeTabId: active }, scrollback };
}
