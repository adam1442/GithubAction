import { toast } from '../ui/Toasts';
import type { Backend, ProfileDef } from '../backend/types';
import { TabView, type TabViewHost } from '../layout/TabView';
import { findLeaf, leaves, makeLeaf, autoDir, type Dir, type Edge } from '../layout/paneTree';
import { activeTab, closePane, focusPane, movePane, resizeSplit, setLeafCwd, setLeafTitle, splitPane, swapPanes, toggleZoom, type Workspace } from '../layout/workspace';
import type { TerminalView } from '../terminal/TerminalView';
import { onPaneCwd, paneShell } from '../terminal/shellIntegration';
import { lastSegment } from '../terminal/cwd';
import { profileOrDefault } from './profiles';
import { leafCwdInfo, markLeaves } from './spawnCwd';
import { appStore, type Settings } from './store';

/** Owns one TabView per *visited* tab (tabs restored from disk are created lazily on first activation) and syncs them from the store. */
export class WorkspaceController implements TabViewHost {
  private readonly views = new Map<string, TabView>();
  private readonly sizes = new Map<string, { cols: number; rows: number }>();
  private restore = new Map<string, string>();

  constructor(private readonly host: HTMLElement, readonly backend: Backend) {}

  setRestore(map: Record<string, string>): void { this.restore = new Map(Object.entries(map)); }

  start(): void {
    // the shell's reported directory is mirrored into the workspace (session restore) and may name the tab
    onPaneCwd((leafId, cwd) => {
      const tab = appStore.get().workspace.tabs.find((t) => leaves(t.root).some((l) => l.id === leafId));
      if (!tab) return;
      this.mut((w) => setLeafCwd(w, tab.id, leafId, cwd));
      if (appStore.get().settings.tabTitleFromCwd && !findLeaf(tab.root, leafId)?.title && !paneShell.get()[leafId]?.title) {
        this.mut((w) => setLeafTitle(w, tab.id, leafId, lastSegment(cwd)));
      }
    });
    appStore.subscribe((s, p) => { if (s.workspace !== p.workspace || s.profiles !== p.profiles || s.settings !== p.settings) this.sync(); });
    this.sync();
  }

  private sync(): void {
    const { workspace: ws, flags } = appStore.get();
    const ids = new Set(ws.tabs.map((t) => t.id));
    const liveLeaves = new Set<string>();
    for (const [id, v] of this.views) if (!ids.has(id)) { v.dispose(); this.views.delete(id); }
    // hide first so their WebGL contexts are released before the newly visible tab acquires its own
    for (const pass of [false, true]) {
      for (const tab of ws.tabs) {
        const active = tab.id === ws.activeTabId;
        if (active !== pass) continue;
        let v = this.views.get(tab.id);
        if (!v) {
          if (!active) continue;
          v = new TabView(this.host, this, tab);
          this.views.set(tab.id, v);
        }
        v.update(tab, active);
      }
    }
    for (const t of ws.tabs) leaves(t.root).forEach((l) => liveLeaves.add(l.id));
    for (const k of this.sizes.keys()) if (!liveLeaves.has(k)) this.sizes.delete(k);
    const at = activeTab(ws);
    if (at) {
      const sz = this.sizes.get(at.focusedPaneId);
      if (sz) appStore.set({ cols: sz.cols, rows: sz.rows });
    }
    const stale = Object.keys(flags).filter((k) => !ids.has(k) || (k === ws.activeTabId));
    if (stale.length) appStore.set((s) => { const f = { ...s.flags }; stale.forEach((k) => delete f[k]); return { flags: f }; });
  }

  private mut(fn: (w: Workspace) => Workspace): void {
    const cur = appStore.get().workspace;
    const next = fn(cur);
    if (next !== cur) appStore.set({ workspace: next });
  }

  // ---- TabViewHost ----
  profile(id: string): ProfileDef { return profileOrDefault(id); }
  settings(): Settings { return appStore.get().settings; }
  restoreContent(leafId: string): string | undefined {
    const c = this.restore.get(leafId);
    this.restore.delete(leafId);
    return c;
  }
  focusPane(tabId: string, leafId: string): void { this.mut((w) => focusPane(w, tabId, leafId)); }
  title(tabId: string, leafId: string, title: string): void {
    this.mut((w) => setLeafTitle(w, tabId, leafId, title));
    void this.refreshCwd(tabId, leafId);
  }
  size(tabId: string, leafId: string, cols: number, rows: number): void {
    this.sizes.set(leafId, { cols, rows });
    const at = activeTab(appStore.get().workspace);
    if (at && at.id === tabId && at.focusedPaneId === leafId) appStore.set({ cols, rows });
  }
  hiddenOutput(tabId: string): void { this.flag(tabId, 'activity'); }
  /** A command finished: background tabs get a ✓/✗ badge, an unfocused / background situation an in-app notice (only above `longCommandSeconds`). */
  commandDone(tabId: string, code: number | null, ms: number): void {
    const s = appStore.get();
    if (ms < s.settings.longCommandSeconds * 1000) return;
    const inBackgroundTab = tabId !== s.workspace.activeTabId;
    if (!inBackgroundTab && document.hasFocus()) return;
    const ok = code === null || code === 0;
    if (inBackgroundTab) appStore.set((st) => ({ flags: { ...st.flags, [tabId]: { ...st.flags[tabId], done: { ok, ms } } } }));
    const secs = Math.round(ms / 1000);
    const took = secs >= 60 ? `${Math.floor(secs / 60)} min ${secs % 60} s` : `${Math.max(1, secs)} s`;
    toast(ok ? `Command finished · ${took}` : `Command failed (exit ${code}) · ${took}`, ok ? 'success' : 'danger', { duration: 4200, once: `done-${tabId}` });
  }
  bell(tabId: string): void { this.flag(tabId, 'bell'); }
  private flag(tabId: string, k: 'activity' | 'bell'): void {
    if (tabId === appStore.get().workspace.activeTabId) return;
    appStore.set((s) => (s.flags[tabId]?.[k] ? {} : { flags: { ...s.flags, [tabId]: { ...s.flags[tabId], [k]: true } } }));
  }
  split(tabId: string, leafId: string, dir: Dir | 'auto', after = true): void {
    const tab = appStore.get().workspace.tabs.find((t) => t.id === tabId);
    const src = tab && leaves(tab.root).find((l) => l.id === leafId);
    if (!tab || !src) return;
    let d: Dir;
    if (dir === 'auto') { const sz = this.views.get(tabId)?.leafSize(leafId); d = sz ? autoDir(sz.w, sz.h) : 'row'; } else d = dir;
    const cwd = leafCwdInfo(src)?.path ?? src.cwd;
    const fresh = makeLeaf(src.profileId, cwd ? { cwd } : {});
    markLeaves([fresh.id], 'split', cwd ? 'osc' : 'profile');
    this.mut((w) => splitPane(w, tabId, leafId, d, fresh, after));
  }
  closePane(tabId: string, leafId: string): void {
    this.mut((w) => closePane(w, tabId, leafId));
    if (!appStore.get().workspace.tabs.length) void this.backend.window.close();
  }
  zoom(tabId: string, leafId: string): void { this.mut((w) => toggleZoom(w, tabId, leafId)); }
  commitRatio(tabId: string, splitId: string, ratio: number): void {
    this.mut((w) => resizeSplit(w, tabId, splitId, ratio));
    this.views.get(tabId)?.update(activeTabOf(tabId), true); // re-apply committed layout (also reverts a drag preview that changed nothing)
  }
  swap(tabId: string, a: string, b: string): void { this.mut((w) => swapPanes(w, tabId, a, b)); }
  move(tabId: string, src: string, target: string, edge: Edge): void { this.mut((w) => movePane(w, tabId, src, target, edge)); }

  private async refreshCwd(tabId: string, leafId: string): Promise<void> {
    const cwd = await this.views.get(tabId)?.viewOf(leafId)?.getCwd();
    if (cwd) this.mut((w) => setLeafCwd(w, tabId, leafId, cwd));
  }

  // ---- queries used by commands / persistence / debug ----
  focusedTerminal(): TerminalView | null {
    const id = appStore.get().workspace.activeTabId;
    return this.views.get(id)?.focusedView() ?? null;
  }
  /** The terminal of a pane id, whichever tab it lives in (used by file drops). */
  viewOfLeaf(leafId: string): TerminalView | null {
    for (const tv of this.views.values()) {
      const v = tv.viewOf(leafId);
      if (v) return v;
    }
    return null;
  }
  focusActive(): void { this.views.get(appStore.get().workspace.activeTabId)?.focusFocused(); }
  snapshotScrollback(lines: number): Record<string, string> {
    const out: Record<string, string> = {};
    for (const v of this.views.values()) Object.assign(out, v.scrollback(lines));
    return out;
  }
  tabViewCount(): number { return this.views.size; }
  leafViewCount(): number { let n = 0; this.views.forEach((v) => { n += v.leafCount; }); return n; }
}

function activeTabOf(tabId: string) {
  const ws = appStore.get().workspace;
  return ws.tabs.find((t) => t.id === tabId) ?? ws.tabs[0];
}

let instance: WorkspaceController | null = null;
export function setController(c: WorkspaceController): void { instance = c; }
export function getController(): WorkspaceController {
  if (!instance) throw new Error('Workspace controller not ready');
  return instance;
}
