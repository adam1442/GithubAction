// Stage 06 smoke (jsdom): idle-zero audit with 4 tabs / 6 panes, flood probe, leak test, big paste, spawn-failure card, visibility gating.
// Setup: npm i --no-save jsdom && npx esbuild src/main.ts --bundle --format=iife --outfile=/tmp/smoke.js --loader:.css=empty --loader:.woff2=empty --define:import.meta.env.DEV=false && node --expose-gc scripts/smoke06.mjs
import fs from 'node:fs';
import { JSDOM } from 'jsdom';

const code = fs.readFileSync('/tmp/smoke.js', 'utf8');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const errors = [];
const dom = new JSDOM('<!doctype html><html><body><div id="root"></div></body></html>', { runScripts: 'outside-only', pretendToBeVisual: true, url: 'http://localhost/?debug=1' });
const w = dom.window;
w.matchMedia = () => ({ matches: false, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} });
w.ResizeObserver = class { observe() {} unobserve() {} disconnect() {} };
Object.defineProperty(w.document, 'fonts', { value: { load: async () => [], ready: Promise.resolve(), addEventListener() {}, removeEventListener() {} } });
w.HTMLCanvasElement.prototype.getContext = () => null;
w.Element.prototype.animate = () => ({});
w.Element.prototype.scrollTo = () => {};
w.Element.prototype.scrollIntoView = () => {};
w.structuredClone = structuredClone;
const marks0 = [];
w.performance.mark = (name) => { marks0.push({ name, startTime: w.performance.now() }); };
w.performance.getEntriesByType = (t) => (t === 'mark' ? marks0 : []);
w.MessageChannel = MessageChannel;
const realRect = w.Element.prototype.getBoundingClientRect;
w.Element.prototype.getBoundingClientRect = function () {
  if (this.classList?.contains('xterm-screen')) return { left: 0, top: 0, right: 640, bottom: 480, width: 640, height: 480, x: 0, y: 0 };
  return realRect.call(this);
};
w.document.createRange = () => ({ setStart() {}, setEnd() {}, getClientRects: () => [{ left: 10, right: 18, top: 0, bottom: 20, width: 8, height: 20 }] });
w.localStorage.setItem('kekenik.profiles', JSON.stringify({ version: 1, custom: [{ id: 'broken', name: 'Broken', kind: 'custom', command: 'missing.exe', args: [] }], overrides: {}, order: [] }));
w.localStorage.setItem('kekenik.settings', JSON.stringify({ version: 2, onboarded: true, cursorBlinkStopSec: Number(process.env.STOP ?? 3) }));
w.addEventListener('error', (e) => errors.push(String(e.error ?? e.message)));
w.eval(code);

const d = w.document;
const one = (s) => d.querySelector(s);
let fails = 0;
const chk = (name, cond, extra = '') => { if (!cond) fails++; process.stdout.write(`${cond ? 'PASS' : 'FAIL'}  ${name}${extra !== '' ? `  — ${extra}` : ''}\n`); };
const mb = () => Math.round(process.memoryUsage().heapUsed / 104857.6) / 10;
const api = () => w.__kekenikDebug;

await sleep(1500);
chk('debug API present (?debug=1)', !!api() && typeof api().assertIdle === 'function');
chk('debug HUD present', !!one('.dbg-hud'));
chk('terminal booted', !!one('.xterm-helper-textarea'));
const marks = Object.keys(api().startup());
chk('startup marks', ['app-start', 'fonts-ready', 'terminal-ready', 'first-prompt'].every((m) => marks.includes(m)), marks.join(','));

// 4 tabs, 6 panes
api().run('pane.splitRight'); await sleep(200);
api().run('tab.new'); await sleep(200);
api().run('pane.splitDown'); await sleep(200);
api().run('tab.new'); await sleep(200);
api().run('tab.new'); await sleep(200);
await sleep(100);
const st = api().stats();
chk('4 tabs / 6 panes open', st.tabs === 4 && st.panes === 6, `tabs=${st.tabs} panes=${st.panes} xterm=${st.xtermInstances}`);

// idle-zero
const idle = await api().assertIdle({ ms: 3000 });
chk('assertIdle() passes', idle.ok, idle.ok ? `settled ${idle.settledMs} ms, 3000 ms window` : idle.violations.join(' || '));
process.stdout.write(`  one-shots pending: ${idle.oneShotsPending.length} ${JSON.stringify(idle.oneShotsPending.slice(0, 5))}\n`);
process.stdout.write(`  stats: ${JSON.stringify(idle.stats)}\n`);

if (process.env.ONLY_IDLE) { process.stdout.write(fails ? 'FAILED\n' : 'OK\n'); process.exit(fails ? 1 : 0); }
// flood
global.gc?.();
const h0 = mb();
const probe = await api().floodProbe();
process.stdout.write(`  floodProbe: ${JSON.stringify(probe)}\n`);
chk('flood finished', probe.finished === true, `${probe.durationMs} ms`);
{ const tt = api().activeTerm(); const len = tt.buffer.normal.length; chk('scrollback trimmed after 200k lines (≤ scrollback + rows)', len <= 5000 + tt.rows, `${len} lines kept`); }
await sleep(500); global.gc?.();
process.stdout.write(`  node heap: ${h0} MB → ${mb()} MB after flood\n`);
const idle2 = await api().assertIdle({ ms: 1500 });
chk('idle again after flood', idle2.ok, idle2.violations.join(' || '));

// big paste (1 MB, no newlines → must not throw / freeze), then Ctrl+C
const ta = one('.xterm-helper-textarea');
const big = 'x'.repeat(1 << 20);
const t0 = Date.now();
const pe = new w.Event('paste', { bubbles: true, cancelable: true }); pe.clipboardData = { getData: () => big };
one('.xterm').dispatchEvent(pe);
await sleep(300);
chk('1 MB paste accepted without blocking (first 300 ms)', Date.now() - t0 < 1500, `${Date.now() - t0} ms`);
ta.dispatchEvent(new w.KeyboardEvent('keydown', { key: 'c', code: 'KeyC', keyCode: 67, ctrlKey: true, bubbles: true, cancelable: true }));
await sleep(200);

// visibility gating
w.onVisibilityChange(false); await sleep(50);
chk('host hidden class', d.documentElement.classList.contains('is-host-hidden'));
w.onVisibilityChange(true); await sleep(50);
chk('host visible again', !d.documentElement.classList.contains('is-host-hidden'));


// Ctrl+C during flood, binary garbage, spawn failure card
const activeTa = () => (d.activeElement?.classList?.contains('xterm-helper-textarea') ? d.activeElement : one('.tab-layer:not(.is-hidden) .xterm-helper-textarea'));
const typeLine = async (text) => {
  const t = activeTa(); t.focus();
  const e = new w.Event('paste', { bubbles: true, cancelable: true }); e.clipboardData = { getData: () => text };
  one('.tab-layer:not(.is-hidden) .xterm').dispatchEvent(e);
  await sleep(50);
  t.dispatchEvent(new w.KeyboardEvent('keydown', { key: 'Enter', code: 'Enter', keyCode: 13, bubbles: true, cancelable: true }));
};
const ctrlC = () => activeTa().dispatchEvent(new w.KeyboardEvent('keydown', { key: 'c', code: 'KeyC', keyCode: 67, ctrlKey: true, bubbles: true, cancelable: true }));
const screenOf = () => [...d.querySelectorAll('.tab-layer:not(.is-hidden) .leaf.is-focused .xterm-rows > div, .tab-layer:not(.is-hidden) .xterm-rows > div')].map((r) => r.textContent).join('\n');
await sleep(500);
await typeLine('flood'); await sleep(1500); ctrlC(); await sleep(1500);
chk('Ctrl+C stops flood and returns to the prompt (exit 130)', /flood\^C/.test(screenOf()) && /130/.test(screenOf()), screenOf().split('\n').filter(Boolean).slice(-4).join(' ⏎ ').slice(0, 300));
await typeLine('cat /dev/urandom'); await sleep(1500); ctrlC(); await sleep(1500);
chk('binary garbage stream survives and Ctrl+C works', /\^C/.test(screenOf()) && errors.length === 0, errors[0] ?? '');
await typeLine('echo still-alive'); await sleep(400);
chk('terminal responsive after garbage', /still-alive/.test(screenOf()));
api().newTab('broken'); await sleep(900);
const card = one('.spawn-err');
chk('spawn failure shows in-pane card', !!card && /Couldn't start Broken/.test(card.textContent) && /Retry/.test(card.textContent) && /Edit profile/.test(card.textContent), card?.textContent?.slice(0, 80));
card?.querySelector('.se-btn.is-primary')?.dispatchEvent(new w.MouseEvent('click', { bubbles: true }));
await sleep(500);
chk('Retry re-spawns (card shows again, only one)', d.querySelectorAll('.spawn-err').length === 1);
card?.querySelectorAll('.se-btn')[1]?.dispatchEvent(new w.MouseEvent('click', { bubbles: true }));
await sleep(600);
chk('Edit profile opens the editor', !!one('[data-modal]'));
d.dispatchEvent(new w.KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
one('[data-modal]')?.dispatchEvent(new w.KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
await sleep(300);
api().run('tab.close'); await sleep(500);
chk('tab roles', !!one('[role=tablist] [role=tab][aria-controls]') && !!one('[role=tabpanel][aria-labelledby]'));

// leak test (reduced)
global.gc?.();
const leak = await api().leakTest({ tabs: 15, panels: 10, floods: 1 });
chk('leak test (15 tabs, 10 panel cycles, 1 flood)', leak.ok, leak.ok ? JSON.stringify(leak.delta) : leak.problems.join('; '));
process.stdout.write(`  leak phases: ${JSON.stringify(leak.phases)}\n  before: ${JSON.stringify(leak.before)}\n  after:  ${JSON.stringify(leak.after)}\n`);

chk('no runtime errors', errors.length === 0, errors.slice(0, 3).join(' | '));
process.stdout.write(fails ? `\n${fails} FAILED\n` : '\nALL OK\n');
process.exit(fails ? 1 : 0);
