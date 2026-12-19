/**
 * Idle-cost instrumentation. Loaded (before the app) only when DEBUG is true: dev server or `?debug=1`.
 * Wraps timers, rAF, listeners and ResizeObserver so `__kekenikDebug.assertIdle()` can prove that nothing recurring runs.
 */
import { counters, webglPool } from '../terminal/lifecycle';
import { startupTimings } from './perf';

type Json = Record<string, unknown>;
interface Site { kind: string; stack: string; delay: number; at: number }

const nTimeout = window.setTimeout.bind(window);
const nClearTimeout = window.clearTimeout.bind(window);
const nInterval = window.setInterval.bind(window);
const nClearInterval = window.clearInterval.bind(window);
const nRaf = window.requestAnimationFrame.bind(window);
const nCancelRaf = window.cancelAnimationFrame.bind(window);
/** Un-instrumented primitives for the debug tools themselves. */
export const native = { setTimeout: nTimeout, clearTimeout: nClearTimeout, raf: nRaf };

const timeouts = new Map<number, Site>();
const intervals = new Map<number, Site>();
const frames = new Map<number, Site>();
const win = { timeouts: 0, intervals: 0, raf: 0, roCallbacks: 0, animations: 0 };
const windowSites = new Map<string, number>();
let recording = false;
let lastInput = performance.now();

function site(kind: string, delay: number): Site {
  const stack = (new Error().stack ?? '').split('\n').slice(3, 5).map((l) => l.trim().replace(/^at\s+/, '').replace(/\(?(?:https?|file):\/\/[^/]*\//, '(').slice(0, 96)).join(' ← ');
  const s = { kind, delay, at: performance.now(), stack };
  if (recording) { const k = `${kind} ${stack}`; windowSites.set(k, (windowSites.get(k) ?? 0) + 1); }
  return s;
}

window.setTimeout = ((handler: TimerHandler, delay?: number, ...args: unknown[]) => {
  if (typeof handler !== 'function') return nTimeout(handler, delay, ...args);
  win.timeouts++;
  const s = site('timeout', delay ?? 0);
  const id: number = nTimeout(() => { timeouts.delete(id); handler(...args); }, delay);
  timeouts.set(id, s);
  return id;
}) as typeof window.setTimeout;
window.clearTimeout = ((id?: number) => { if (id !== undefined) { timeouts.delete(id); intervals.delete(id); } nClearTimeout(id); }) as typeof window.clearTimeout;
window.setInterval = ((handler: TimerHandler, delay?: number, ...args: unknown[]) => {
  win.intervals++;
  const id = nInterval(handler, delay, ...args);
  intervals.set(id, site('interval', delay ?? 0));
  return id;
}) as typeof window.setInterval;
window.clearInterval = ((id?: number) => { if (id !== undefined) { intervals.delete(id); timeouts.delete(id); } nClearInterval(id); }) as typeof window.clearInterval;
window.requestAnimationFrame = ((cb: FrameRequestCallback) => {
  win.raf++;
  const s = site('raf', 0);
  const id = nRaf((t) => { frames.delete(id); cb(t); });
  frames.set(id, s);
  return id;
}) as typeof window.requestAnimationFrame;
window.cancelAnimationFrame = ((id: number) => { frames.delete(id); nCancelRaf(id); }) as typeof window.cancelAnimationFrame;

// ── listeners (approximate: AbortSignal removals and GC'd nodes are not seen). "global" = window/document/body/matchMedia/fonts.
const proto = EventTarget.prototype;
const nAdd = proto.addEventListener;
const nRemove = proto.removeEventListener;
const per = new WeakMap<EventTarget, Set<string>>();
const ids = new WeakMap<object, number>();
let nextId = 1;
let listenersTotal = 0;
let listenersGlobal = 0;
const isGlobal = (t: EventTarget): boolean =>
  t === window || t === document || t === document.documentElement || t === document.body ||
  (typeof MediaQueryList !== 'undefined' && t instanceof MediaQueryList) || t === document.fonts;
function track(t: EventTarget, type: string, l: EventListenerOrEventListenerObject | null, opt: boolean | AddEventListenerOptions | EventListenerOptions | undefined, add: boolean): void {
  if (!l) return;
  if (add && typeof opt === 'object' && (opt as AddEventListenerOptions).once) return;
  const capture = typeof opt === 'boolean' ? opt : !!opt?.capture;
  let id = ids.get(l);
  if (!id) { id = nextId++; ids.set(l, id); }
  let set = per.get(t);
  if (!set) { if (!add) return; set = new Set(); per.set(t, set); }
  const key = `${type}|${capture}|${id}`;
  if (add === set.has(key)) return;
  if (add) set.add(key); else set.delete(key);
  const d = add ? 1 : -1;
  listenersTotal += d;
  if (isGlobal(t)) listenersGlobal += d;
}
proto.addEventListener = function (this: EventTarget, type: string, l: EventListenerOrEventListenerObject | null, opt?: boolean | AddEventListenerOptions): void {
  track(this, type, l, opt, true);
  nAdd.call(this, type, l, opt);
};
proto.removeEventListener = function (this: EventTarget, type: string, l: EventListenerOrEventListenerObject | null, opt?: boolean | EventListenerOptions): void {
  track(this, type, l, opt, false);
  nRemove.call(this, type, l, opt);
};

// ── ResizeObserver
const NativeRO = typeof ResizeObserver === 'undefined' ? null : ResizeObserver;
const roLive = new Set<ResizeObserver>();
if (NativeRO) {
  window.ResizeObserver = class extends NativeRO {
    constructor(cb: ResizeObserverCallback) {
      super((entries, obs) => { win.roCallbacks++; cb(entries, obs); });
      roLive.add(this);
    }
    disconnect(): void { roLive.delete(this); super.disconnect(); }
  } as typeof ResizeObserver;
}

// ── activity + animations (native listeners: not counted)
const touch = (): void => { lastInput = performance.now(); };
for (const ev of ['keydown', 'pointerdown', 'wheel', 'focusin', 'paste']) nAdd.call(window, ev, touch, true);
const onAnim = (): void => { win.animations++; };
nAdd.call(document, 'animationstart', onAnim, true);
nAdd.call(document, 'transitionrun', onAnim, true);

interface PerfMem { memory?: { usedJSHeapSize: number } }
export const heapMB = (): number | null => {
  const m = (performance as Performance & PerfMem).memory;
  return m ? Math.round((m.usedJSHeapSize / 1048576) * 10) / 10 : null;
};

let provider: () => Json = () => ({});
let settleProvider: () => number = () => 0;
/** Extra stats (tabs, panes…) supplied once the controller exists. */
export const setStatsProvider = (fn: () => Json): void => { provider = fn; };
/** Milliseconds until one-shot "stop after inactivity" timers (cursor blink) have fired, given the last user activity. */
export const setSettleProvider = (fn: (sinceActivityMs: number) => number): void => { settleProvider = () => fn(performance.now() - lastInput); };
export const sleep = (ms: number): Promise<void> => new Promise((r) => { nTimeout(r, ms); });

export function stats(): Json {
  const anims = typeof document.getAnimations === 'function' ? document.getAnimations() : [];
  return {
    xtermInstances: counters.terminals, ptys: counters.ptys, bagListeners: counters.listeners, bagObservers: counters.observers,
    webglContexts: webglPool.size,
    timeoutsPending: timeouts.size, intervalsLive: intervals.size, rafPending: frames.size,
    animationsTotal: anims.length, animationsRunning: anims.filter((a) => a.playState === 'running').length,
    resizeObservers: roLive.size, listenersGlobal, listenersTotal,
    domNodes: document.getElementsByTagName('*').length,
    heapMB: heapMB(),
    ...provider(),
  };
}

export interface IdleReport { ok: boolean; windowMs: number; settledMs: number; violations: string[]; oneShotsPending: string[]; stats: Json }

/**
 * Waits for pending "stop after N seconds" one-shots (cursor blink), then observes `ms` of silence and fails on ANY
 * recurring work: live intervals, rAF/timeouts scheduled, animations started or running, ResizeObserver callbacks, user input.
 */
export async function assertIdle(o: { ms?: number } = {}): Promise<IdleReport> {
  const ms = o.ms ?? 3000;
  const settledMs = Math.max(0, settleProvider());
  if (settledMs) await sleep(settledMs);
  windowSites.clear();
  Object.assign(win, { timeouts: 0, intervals: 0, raf: 0, roCallbacks: 0, animations: 0 });
  const t0 = performance.now();
  recording = true;
  await sleep(ms);
  recording = false;
  const violations: string[] = [];
  const top = (kind: string): string => [...windowSites].filter(([k]) => k.startsWith(kind)).sort((a, b) => b[1] - a[1]).slice(0, 4).map(([k, n]) => `${n}× ${k}`).join(' | ');
  for (const [id, s] of intervals) violations.push(`live setInterval #${id} (${s.delay} ms) ${s.stack}`);
  if (win.timeouts) violations.push(`${win.timeouts} setTimeout call(s) while idle: ${top('timeout')}`);
  if (win.raf) violations.push(`${win.raf} requestAnimationFrame call(s) while idle: ${top('raf')}`);
  if (frames.size) violations.push(`${frames.size} rAF still pending`);
  if (win.roCallbacks) violations.push(`${win.roCallbacks} ResizeObserver callback(s) while idle`);
  const running = (typeof document.getAnimations === 'function' ? document.getAnimations() : []).filter((a) => a.playState === 'running');
  if (running.length) violations.push(`${running.length} running animation(s): ${running.slice(0, 3).map((a) => (a as CSSAnimation).animationName ?? (a as CSSTransition).transitionProperty ?? 'anim').join(', ')}`);
  if (win.animations) violations.push(`${win.animations} animation/transition start(s) while idle`);
  if (lastInput > t0) violations.push('user input during the window — result inconclusive, run again hands-off');
  const now = performance.now();
  const oneShotsPending = [...timeouts.values()].map((s) => `${Math.round(s.delay)} ms (age ${Math.round(now - s.at)}) ${s.stack}`);
  return { ok: violations.length === 0, windowMs: ms, settledMs, violations, oneShotsPending, stats: stats() };
}

window.__kekenikDebug = {
  ...window.__kekenikDebug,
  counters, stats, assertIdle,
  startup: startupTimings,
  report: () => ({ ...win, liveIntervals: [...intervals.values()].map((s) => s.stack), pendingTimeouts: timeouts.size, pendingRaf: frames.size }),
};
