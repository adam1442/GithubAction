import type { Backend, GitStatus } from '../backend/types';
import { appStore } from '../app/store';
import { activeTab } from '../layout/workspace';
import { onCommandFinished, onPromptReady, paneCwd } from '../terminal/shellIntegration';

export interface GitSnap { status: GitStatus | null; loaded: boolean; error: string | null }
export const EMPTY_SNAP: GitSnap = { status: null, loaded: false, error: null };
type Cb = (s: GitSnap) => void;

/**
 * Repository status cache. Event-driven: callers (shell integration, window focus, tab activation, mutations) ask for a
 * refresh; bursts are coalesced into one `setTimeout(0)` flush, identical in-flight requests are deduplicated, and nothing
 * runs while the window is hidden (one refresh happens when it becomes visible again). There are no intervals anywhere.
 */
export class GitService {
  private backend: Backend | null = null;
  private roots = new Map<string, string | null>(); // cwd → repository root (null = not a repo)
  private snaps = new Map<string, GitSnap>(); // root (or "!cwd") → snapshot
  private subs = new Map<string, Set<Cb>>();
  private queued = new Set<string>();
  private waiters = new Map<string, (() => void)[]>();
  private inflight = new Map<string, Promise<void>>();
  private again = new Set<string>();
  private hiddenDirty = new Set<string>();
  private scheduled = false;

  attach(b: Backend): void { this.backend = b; }

  private key(cwd: string): string {
    const r = this.roots.get(cwd);
    return r === undefined ? `?${cwd}` : r ?? `!${cwd}`;
  }

  /** Synchronous cached snapshot (never triggers work). */
  peek(cwd: string): GitSnap { return this.snaps.get(this.key(cwd)) ?? EMPTY_SNAP; }

  async getStatus(cwd: string): Promise<GitSnap> {
    if (!this.peek(cwd).loaded) await this.refresh(cwd, 'getStatus');
    return this.peek(cwd);
  }

  subscribe(cwd: string, cb: Cb): () => void {
    let set = this.subs.get(cwd);
    if (!set) this.subs.set(cwd, (set = new Set()));
    set.add(cb);
    if (this.peek(cwd).loaded) cb(this.peek(cwd)); else void this.refresh(cwd, 'subscribe');
    return () => {
      set.delete(cb);
      if (!set.size) this.subs.delete(cwd);
    };
  }

  refresh(cwd: string, _reason: string, force = false): Promise<void> {
    if (!appStore.get().settings.gitEnabled || !this.backend) return Promise.resolve();
    if (!force && document.visibilityState === 'hidden') { this.hiddenDirty.add(cwd); return Promise.resolve(); }
    this.queued.add(cwd);
    if (!this.scheduled) {
      this.scheduled = true;
      setTimeout(() => this.flush(), 0); // one-shot coalescing of a burst of triggers
    }
    return new Promise((res) => this.waiters.set(cwd, [...(this.waiters.get(cwd) ?? []), res]));
  }

  refreshSubscribed(reason: string): void { for (const c of this.subs.keys()) void this.refresh(c, reason); }

  flushHidden(): void {
    const dirty = new Set([...this.hiddenDirty, ...this.subs.keys()]);
    this.hiddenDirty.clear();
    dirty.forEach((c) => void this.refresh(c, 'visible'));
  }

  private flush(): void {
    this.scheduled = false;
    const batch = [...this.queued];
    this.queued.clear();
    const groups = new Map<string, string[]>(); // same repository root → one status call
    for (const cwd of batch) {
      const k = this.roots.get(cwd) ?? cwd;
      groups.set(k, [...(groups.get(k) ?? []), cwd]);
    }
    for (const cwds of groups.values()) {
      void this.run(cwds[0]).then(() => {
        for (const c of cwds) { this.waiters.get(c)?.forEach((r) => r()); this.waiters.delete(c); }
      });
    }
  }

  private run(cwd: string): Promise<void> {
    const existing = this.inflight.get(cwd);
    if (existing) { this.again.add(cwd); return existing; }
    const p = this.fetchStatus(cwd).finally(() => {
      this.inflight.delete(cwd);
      if (this.again.delete(cwd)) void this.run(cwd);
    });
    this.inflight.set(cwd, p);
    return p;
  }

  private async fetchStatus(cwd: string): Promise<void> {
    const s = appStore.get().settings;
    let snap: GitSnap;
    try {
      const status = await (this.backend as Backend).git.status(cwd, { untracked: 'normal', limit: s.gitMaxFiles, ignoreSubmodules: s.gitIgnoreSubmodules });
      this.roots.set(cwd, status?.root ?? null);
      snap = { status, loaded: true, error: null };
    } catch (e) {
      if (!this.roots.has(cwd)) this.roots.set(cwd, null);
      snap = { status: this.peek(cwd).status, loaded: true, error: e instanceof Error ? e.message : String(e) };
    }
    this.publish(cwd, snap);
  }

  private publish(cwd: string, snap: GitSnap): void {
    const key = this.key(cwd);
    const prev = this.snaps.get(key);
    if (prev && JSON.stringify(prev) === JSON.stringify(snap)) return; // unchanged → no re-render anywhere
    this.snaps.set(key, snap);
    for (const [c, set] of this.subs) if (this.key(c) === key) set.forEach((cb) => cb(snap));
  }

  // ───────── mutations: run, then refresh immediately (even when hidden)
  private async mutate(cwd: string, op: (g: Backend['git']) => Promise<void>): Promise<void> {
    try { await op((this.backend as Backend).git); } finally { await this.refresh(cwd, 'mutation', true); }
  }
  stage(cwd: string, paths: string[]): Promise<void> { return this.mutate(cwd, (g) => g.stage(cwd, paths)); }
  unstage(cwd: string, paths: string[]): Promise<void> { return this.mutate(cwd, (g) => g.unstage(cwd, paths)); }
  commit(cwd: string, message: string, amend: boolean): Promise<void> { return this.mutate(cwd, (g) => g.commit(cwd, message, amend)); }
  checkout(cwd: string, ref: string, create = false): Promise<void> { return this.mutate(cwd, (g) => g.checkout(cwd, ref, { create })); }
  get git(): Backend['git'] { return (this.backend as Backend).git; }
}

export const gitService = new GitService();

/** Wires every refresh trigger. Called once from bootstrap. */
export function installGit(backend: Backend): void {
  gitService.attach(backend);
  const lastCwd = new Map<string, string>();
  onPromptReady((e) => {
    if (!e.cwd) return;
    if (lastCwd.get(e.leafId) !== e.cwd) { lastCwd.set(e.leafId, e.cwd); void gitService.refresh(e.cwd, 'cwd-changed'); }
  });
  onCommandFinished((e) => { if (e.cwd) void gitService.refresh(e.cwd, 'command-finished'); });
  window.addEventListener('focus', () => { if (appStore.get().settings.gitRefreshOnFocus) gitService.refreshSubscribed('focus'); });
  document.addEventListener('visibilitychange', () => { if (document.visibilityState === 'visible') gitService.flushHidden(); });
  appStore.subscribe((s, prev) => {
    if (s.settings.gitEnabled && !prev.settings.gitEnabled) gitService.refreshSubscribed('enabled');
    if (s.settings.gitIgnoreSubmodules !== prev.settings.gitIgnoreSubmodules || s.settings.gitMaxFiles !== prev.settings.gitMaxFiles) gitService.refreshSubscribed('settings');
    if (s.workspace === prev.workspace) return;
    const a = activeTab(s.workspace);
    const b = activeTab(prev.workspace);
    if (a && (a.id !== b?.id || a.focusedPaneId !== b.focusedPaneId)) {
      const cwd = paneCwd(a.focusedPaneId);
      if (cwd) void gitService.refresh(cwd, 'tab-activated');
    }
  });
}
