/**
 * Preview-only: `?simulateHidden=1` makes `npmsim` run while the page behaves like a minimised window — requestAnimationFrame is a no-op,
 * timers never fire (their callbacks are parked), the app is told it is hidden. The output path must not care; on thaw the parked timers are replayed.
 */
interface Parked { handler: TimerHandler; delay: number | undefined; args: unknown[] }

export const simulateHiddenRequested = (): boolean => new URLSearchParams(window.location.search).get('simulateHidden') === '1';

let frozen = false;
let fake = 0;
const parked: Parked[] = [];
let skippedFrames = 0;
let nativeTimeout: typeof window.setTimeout | null = null;
let nativeRaf: typeof window.requestAnimationFrame | null = null;

export function freezeTimers(): void {
  if (frozen) return;
  frozen = true;
  parked.length = 0;
  skippedFrames = 0;
  nativeTimeout = window.setTimeout;
  nativeRaf = window.requestAnimationFrame;
  window.setTimeout = ((handler: TimerHandler, delay?: number, ...args: unknown[]) => { parked.push({ handler, delay, args }); return --fake; }) as typeof window.setTimeout;
  window.requestAnimationFrame = (() => { skippedFrames++; return --fake; }) as typeof window.requestAnimationFrame;
  window.onVisibilityChange?.(false);
}

/** Restores the real functions, replays the parked timers and reports what was deferred. */
export function thawTimers(): { timers: number; frames: number } {
  if (!frozen || !nativeTimeout || !nativeRaf) return { timers: 0, frames: 0 };
  frozen = false;
  window.setTimeout = nativeTimeout;
  window.requestAnimationFrame = nativeRaf;
  const result = { timers: parked.length, frames: skippedFrames };
  window.onVisibilityChange?.(true);
  for (const p of parked.splice(0)) window.setTimeout(p.handler, p.delay, ...p.args);
  return result;
}
