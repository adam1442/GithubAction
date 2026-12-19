// Runtime smoke test (no browser needed). Setup: npm i --no-save jsdom
// Run:   npx esbuild src/main.ts --bundle --format=iife --outfile=/tmp/smoke.js --loader:.css=empty --loader:.woff2=empty --define:import.meta.env.DEV=false && node scripts/smoke.mjs
import fs from 'node:fs';
import { JSDOM } from 'jsdom';

const code = fs.readFileSync('/tmp/smoke.js', 'utf8');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const errors = [];

function boot(storage = {}) {
  storage = { 'kekenik.settings': '{"version":2,"onboarded":true}', ...storage };
  const dom = new JSDOM('<!doctype html><html><body><div id="root"></div></body></html>', { runScripts: 'outside-only', pretendToBeVisual: true, url: 'http://localhost/' });
  const w = dom.window;
  w.matchMedia = () => ({ matches: false, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} });
  w.ResizeObserver = class { observe() {} unobserve() {} disconnect() {} };
  Object.defineProperty(w.document, 'fonts', { value: { load: async () => [], ready: Promise.resolve(), addEventListener() {}, removeEventListener() {} } });
  w.HTMLCanvasElement.prototype.getContext = () => null;
  w.Element.prototype.animate = () => ({});
  w.Element.prototype.scrollTo = () => {};
  w.structuredClone = structuredClone;
  w.addEventListener('error', (e) => errors.push(String(e.error ?? e.message)));
  for (const [k, v] of Object.entries(storage)) w.localStorage.setItem(k, v);
  w.eval(code);
  return w;
}
const key = (w, init) => w.document.body.dispatchEvent(new w.KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }));
const q = (w, sel) => w.document.querySelectorAll(sel).length;
const out = (k, v) => process.stdout.write(`${k.padEnd(34)} ${JSON.stringify(v)}\n`);

const w = boot();
await sleep(600);
out('tabs after boot', q(w, '.tab:not(.is-closing)'));
out('leaves / xterm', [q(w, '.leaf'), q(w, '.xterm')]);
key(w, { key: 'T', code: 'KeyT', ctrlKey: true, shiftKey: true });
key(w, { key: 'T', code: 'KeyT', ctrlKey: true, shiftKey: true });
await sleep(150);
out('tabs after 2x new', q(w, '.tab:not(.is-closing)'));
key(w, { key: '+', code: 'Equal', altKey: true, shiftKey: true });
key(w, { key: '_', code: 'Minus', altKey: true, shiftKey: true });
await sleep(150);
out('leaves / splitters (3 panes)', [q(w, '.tab-layer:not(.is-hidden) .leaf'), q(w, '.tab-layer:not(.is-hidden) .splitter')]);
key(w, { key: 'ArrowLeft', code: 'ArrowLeft', altKey: true });
key(w, { key: 'Z', code: 'KeyZ', ctrlKey: true, shiftKey: true });
await sleep(100);
out('zoomed class', w.document.querySelector('.tab-layer:not(.is-hidden)').classList.contains('is-zoomed'));
key(w, { key: 'Z', code: 'KeyZ', ctrlKey: true, shiftKey: true });
key(w, { key: '2', code: 'Digit2', ctrlKey: true, shiftKey: true });
await sleep(100);
out('active tab index', [...w.document.querySelectorAll('.tab:not(.is-closing)')].findIndex((t) => t.classList.contains('is-active')));
key(w, { key: 'F1', code: 'F1' });
await sleep(50);
out('shortcut rows', q(w, '.sc-row'));
key(w, { key: 'Escape', code: 'Escape' });
await sleep(50);
out('modal closed', q(w, '[data-modal]') === 0);
// inline rename
const tabEl = () => w.document.querySelectorAll('.tab:not(.is-closing)')[0];
tabEl().dispatchEvent(new w.MouseEvent('dblclick', { bubbles: true }));
await sleep(50);
const input = w.document.querySelector('.tab-rename');
out('rename input shown', !!input);
input.value = 'Build server';
input.dispatchEvent(new w.KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
await sleep(50);
out('renamed title', w.document.querySelector('.tab .tab-title')?.textContent);
// profile editor: manage → new → save
key(w, { key: 'F1', code: 'F1' }); key(w, { key: 'Escape', code: 'Escape' });
w.document.querySelector('.tb-new .is-chevron').click();
await sleep(50);
[...w.document.querySelectorAll('.menu-item')].find((b) => b.textContent.includes('Manage profiles')).click();
await sleep(80);
out('profile rows', q(w, '.pm-row'));
w.document.querySelector('.modal-foot .btn-primary').click();
await sleep(80);
const nameInput = w.document.querySelector('.pe input.input');
nameInput.value = 'Dev server';
nameInput.dispatchEvent(new w.Event('input', { bubbles: true }));
w.document.querySelector('.modal-foot .btn-primary').click(); // missing command → validation error
await sleep(50);
out('validation errors shown', q(w, '.field-error'));
const cmd = w.document.querySelectorAll('.pe input.input')[1];
cmd.value = 'wsl.exe';
cmd.dispatchEvent(new w.Event('input', { bubbles: true }));
await sleep(30);
w.document.querySelector('.modal form, form.modal').dispatchEvent(new w.Event('submit', { bubbles: true, cancelable: true }));
await sleep(80);
out('back in manager, rows', q(w, '.pm-row'));
key(w, { key: 'Escape', code: 'Escape' });
await sleep(50);
out('modals closed', q(w, '[data-modal]') === 0);
// middle-click close
const nTabs = q(w, '.tab:not(.is-closing)');
tabEl().dispatchEvent(new w.MouseEvent('auxclick', { bubbles: true, cancelable: true, button: 1 }));
await sleep(250);
out('tabs after middle-click close', [nTabs, q(w, '.tab')]);
w.document.querySelector('.tb-new .is-chevron').click();
await sleep(50);
out('profile menu items', q(w, '.menu-item'));
key(w, { key: 'Escape', code: 'Escape' });
w.document.querySelector('.tab').dispatchEvent(new w.MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 50, clientY: 20 }));
await sleep(50);
out('tab context menu items', q(w, '.menu-item'));
w.document.querySelector('.menu-backdrop').dispatchEvent(new w.Event('pointerdown', { bubbles: true }));
await sleep(700);
const saved = { 'kekenik.workspace': w.localStorage.getItem('kekenik.workspace'), 'kekenik.profiles': w.localStorage.getItem('kekenik.profiles') ?? '' };
out('workspace saved (bytes)', saved['kekenik.workspace']?.length);
const before = w.__kekenikDebug.stats();
const res = await w.__kekenikDebug.stressTabs(50);
out('stats before', before);
out('stats after 50 open/close', res.after);
out('listeners/terminals leak', [res.after.listeners - before.listeners, res.after.terminals - before.terminals, res.after.ptys - before.ptys, res.after.observers - before.observers]);
w.close();

const w2 = boot(Object.fromEntries(Object.entries(saved).filter(([, v]) => v)));
await sleep(600);
out('restored tabs', q(w2, '.tab:not(.is-closing)'));
out('restored leaves (active tab)', q(w2, '.tab-layer:not(.is-hidden) .leaf'));
out('errors', errors);
process.exit(errors.length ? 1 : 0);
