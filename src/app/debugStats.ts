import type { WorkspaceController } from './controller';
import { closeTabById, newTab, splitFocused } from './actions';
import { appStore } from './store';
import { closeModal, openModal } from './ui';
import { gitUi } from '../git/gitUi';
import { typeInTerminal } from '../git/gitActions';
import { onCommandFinished } from '../terminal/shellIntegration';
import { flowSnapshot } from '../terminal/flowStats';
import { assertIdle, heapMB, native, setSettleProvider, setStatsProvider, sleep, stats } from './debug';
import { startupTimings } from './perf';
import { runCommand } from './commands';

type Json = Record<string, unknown>;
export interface LeakOptions { tabs?: number; panels?: number; floods?: number; onProgress?(msg: string): void }

const waitFinished = (ms: number): Promise<boolean> => new Promise((resolve) => {
  const off = onCommandFinished(() => { off(); native.clearTimeout(timer); resolve(true); });
  const timer = native.setTimeout(() => { off(); resolve(false); }, ms);
});

/** Opens/closes tabs (with a split), settings/palette/git panel and runs `flood`; then compares before/after counters. */
async function leakTest(controller: WorkspaceController, o: LeakOptions = {}): Promise<Json> {
  const tabsN = o.tabs ?? 100;
  const panelsN = o.panels ?? 100;
  const floodsN = o.floods ?? 5;
  const say = o.onProgress ?? (() => undefined);
  const gc = (window as Window & { gc?: () => void }).gc;
  gc?.();
  await sleep(400);
  const before = stats();
  const phases: Json = {};
  let t = performance.now();
  for (let i = 0; i < tabsN; i++) {
    newTab();
    await sleep(40);
    splitFocused('auto');
    await sleep(40);
    const ws = appStore.get().workspace;
    if (ws.tabs.length > 1) closeTabById(ws.activeTabId);
    await sleep(20);
    if (i % 10 === 9) say(`tabs ${i + 1}/${tabsN}`);
  }
  phases.tabsMs = Math.round(performance.now() - t);
  t = performance.now();
  for (let i = 0; i < panelsN; i++) {
    openModal({ kind: 'settings' }); await sleep(30); closeModal();
    openModal({ kind: 'palette', mode: 'commands' }); await sleep(20); closeModal();
    gitUi.set({ open: true }); await sleep(30); gitUi.set({ open: false }); await sleep(10);
    if (i % 10 === 9) say(`panels ${i + 1}/${panelsN}`);
  }
  await sleep(300);
  phases.panelsMs = Math.round(performance.now() - t);
  t = performance.now();
  let floodsDone = 0;
  for (let i = 0; i < floodsN; i++) {
    say(`flood ${i + 1}/${floodsN}`);
    const done = waitFinished(180_000);
    if (!typeInTerminal('flood')) { await sleep(1000); continue; }
    if (await done) floodsDone++;
  }
  phases.floodMs = Math.round(performance.now() - t);
  phases.floodsDone = floodsDone;
  await sleep(800);
  gc?.();
  await sleep(300);
  const after = stats();
  const delta: Json = {};
  for (const k of Object.keys(after)) if (typeof after[k] === 'number' && typeof before[k] === 'number') delta[k] = (after[k] as number) - (before[k] as number);
  const d = (k: string): number => (delta[k] as number | undefined) ?? 0;
  const problems: string[] = [];
  for (const k of ['xtermInstances', 'ptys', 'webglContexts', 'resizeObservers', 'tabViews', 'panes', 'domPanes', 'bagObservers']) if (d(k) > 0) problems.push(`${k} +${d(k)}`);
  if (d('listenersGlobal') > 4) problems.push(`listenersGlobal +${d('listenersGlobal')}`);
  if (d('bagListeners') > 4) problems.push(`bagListeners +${d('bagListeners')}`);
  if (d('domNodes') > Math.max(60, (before.domNodes as number) * 0.1)) problems.push(`domNodes +${d('domNodes')}`);
  const hb = before.heapMB as number | null;
  const ha = after.heapMB as number | null;
  if (hb !== null && ha !== null && ha > hb * 1.35 + 8) problems.push(`heap ${hb} → ${ha} MB (run with --js-flags=--expose-gc for a stable number)`);
  void controller;
  return { ok: problems.length === 0, problems, phases, before, after, delta };
}

/** Runs `flood` and samples frame gaps + event-loop lag + long tasks to show the UI stays responsive. */
async function floodProbe(): Promise<Json> {
  const gaps: number[] = [];
  let lag = 0;
  let running = true;
  let last = performance.now();
  let sent = 0;
  const frame = (): void => { const n = performance.now(); gaps.push(n - last); last = n; if (running) native.raf(frame); };
  const mc = new MessageChannel();
  const ping = (): void => { if (!running) return; sent = performance.now(); mc.port2.postMessage(0); };
  mc.port1.onmessage = () => { lag = Math.max(lag, performance.now() - sent); native.setTimeout(ping, 8); };
  let longTasks = 0;
  let longest = 0;
  let po: PerformanceObserver | null = null;
  try {
    po = new PerformanceObserver((l) => { for (const e of l.getEntries()) { longTasks++; longest = Math.max(longest, e.duration); } });
    po.observe({ entryTypes: ['longtask'] });
  } catch { po = null; }
  const h0 = heapMB();
  const t0 = performance.now();
  native.raf(frame);
  ping();
  const started = typeInTerminal('flood');
  const finished = started ? await waitFinished(180_000) : false;
  running = false;
  po?.disconnect();
  mc.port1.close();
  await sleep(500);
  gaps.sort((a, b) => a - b);
  const r = (n: number): number => Math.round(n * 10) / 10;
  return {
    started, finished, durationMs: Math.round(performance.now() - t0),
    frameGapP50: r(gaps[Math.floor(gaps.length * 0.5)] ?? 0), frameGapP95: r(gaps[Math.floor(gaps.length * 0.95)] ?? 0), frameGapMax: r(gaps[gaps.length - 1] ?? 0),
    loopLagMaxMs: r(lag), longTasks, longestTaskMs: r(longest), heapBeforeMB: h0, heapAfterMB: heapMB(),
  };
}

function buildHud(): void {
  const hud = document.createElement('div');
  hud.className = 'dbg-hud';
  hud.innerHTML = '<button class="dbg-tab" aria-expanded="false" aria-label="Debug tools">dbg</button><div class="dbg-body" hidden><div class="dbg-actions"></div><pre class="dbg-out" tabindex="0">ready</pre></div>';
  const tab = hud.querySelector<HTMLButtonElement>('.dbg-tab')!;
  const body = hud.querySelector<HTMLElement>('.dbg-body')!;
  tab.addEventListener('click', () => { body.hidden = !body.hidden; tab.setAttribute('aria-expanded', String(!body.hidden)); });
  const actions = hud.querySelector('.dbg-actions')!;
  const out = hud.querySelector<HTMLElement>('.dbg-out')!;
  const add = (label: string, fn: () => Promise<unknown>): void => {
    const b = document.createElement('button');
    b.textContent = label;
    b.addEventListener('click', () => { b.disabled = true; out.textContent = `${label}…`; void fn().then((r) => { out.textContent = JSON.stringify(r, null, 1); }, (e: unknown) => { out.textContent = String(e); }).finally(() => { b.disabled = false; }); });
    actions.append(b);
  };
  const api = window.__kekenikDebug as Record<string, (...a: unknown[]) => Promise<unknown>>;
  add('Stats', async () => stats());
  add('Idle check', () => assertIdle());
  add('Startup', async () => startupTimings());
  add('Flood probe', () => api.floodProbe());
  add('Leak (quick)', () => api.leakTest({ tabs: 20, panels: 20, floods: 1, onProgress: (m: string) => { out.textContent = m; } }));
  add('Leak (full)', () => api.leakTest({ onProgress: (m: string) => { out.textContent = m; } }));
  document.body.append(hud);
}

export function installDebugStats(controller: WorkspaceController): void {
  setStatsProvider(() => ({
    tabs: appStore.get().workspace.tabs.length,
    tabViews: controller.tabViewCount(),
    panes: controller.leafViewCount(),
    domPanes: document.querySelectorAll('.pane').length,
  }));
  setSettleProvider((since) => {
    const s = appStore.get().settings;
    return s.cursorBlink && s.cursorBlinkStopSec > 0 ? Math.max(0, s.cursorBlinkStopSec * 1000 - since) + 500 : 0;
  });
  const stressTabs = async (n = 50): Promise<Json> => {
    const before = stats();
    for (let i = 0; i < n; i++) {
      newTab();
      await sleep(40);
      if (appStore.get().workspace.tabs.length > 1) closeTabById(appStore.get().workspace.activeTabId);
    }
    await sleep(200);
    return { before, after: stats() };
  };
  window.__kekenikDebug = { ...window.__kekenikDebug, flow: () => flowSnapshot(), run: (id: string) => runCommand(id), activeTerm: () => controller.focusedTerminal()?.term, newTab: (profileId?: string) => newTab(profileId), stressTabs, floodProbe, leakTest: (o?: LeakOptions) => leakTest(controller, o) };
  if (/[?&]debug=1(?:&|$)/.test(window.location.search)) buildHud();
}
