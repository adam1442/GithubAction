// Run with: npx tsx scripts/smoke-npmsim.ts — npmsim must finish with timers frozen and rAF stopped (?simulateHidden=1).
import assert from 'node:assert/strict';

const g = globalThis as Record<string, unknown>;
const realSetTimeout = globalThis.setTimeout;
const win: Record<string, unknown> = { location: { search: '?simulateHidden=1' }, setTimeout: realSetTimeout, requestAnimationFrame: () => 0, onVisibilityChange: (v: boolean) => { visibility.push(v); } };
const visibility: boolean[] = [];
g.window = win;

const { npmsim } = await import('../src/backend/mock/commands/npmsim');
let bytes = 0;
const lines: string[] = [];
let timersDuringRun = 0;
const ctx = {
  signal: new AbortController().signal,
  out: (s: string) => { bytes += s.length; },
  print: (s = '') => { lines.push(s); },
  drain: () => { if (win.setTimeout !== realSetTimeout) timersDuringRun++; return Promise.resolve(); },
};
const code = await npmsim.run(ctx as never);
assert.equal(code, 0);
assert.ok(bytes >= 8 * 1024 * 1024, `8 MB produced (${bytes})`);
assert.ok(timersDuringRun > 0, 'timers were frozen while the command ran');
assert.equal(win.setTimeout, realSetTimeout, 'timers restored afterwards');
assert.deepEqual(visibility, [false, true]);
assert.ok(lines.some((l) => l.includes('finished while')), 'summary printed after the thaw');
process.stdout.write(`npmsim ok: ${(bytes / 1048576).toFixed(1)} MB with timers frozen\n`);
process.exit(0);
