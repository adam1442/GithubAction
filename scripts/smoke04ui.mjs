// Stage 04 UI smoke (jsdom): paste/confirm, right-click copy+paste, Persian overlay in the real app, find bar, palette modes, RTL toggle.
// Setup: npm i --no-save jsdom && npx esbuild src/main.ts --bundle --format=iife --outfile=/tmp/smoke.js --loader:.css=empty --loader:.woff2=empty --define:import.meta.env.DEV=false && node scripts/smoke04ui.mjs
import fs from 'node:fs';
import { JSDOM } from 'jsdom';

const code = fs.readFileSync('/tmp/smoke.js', 'utf8');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const errors = [];
const dom = new JSDOM('<!doctype html><html><body><div id="root"></div></body></html>', { runScripts: 'outside-only', pretendToBeVisual: true, url: 'http://localhost/' });
const w = dom.window;
w.matchMedia = () => ({ matches: false, addEventListener() {}, removeEventListener() {}, addListener() {}, removeListener() {} });
w.ResizeObserver = class { observe() {} unobserve() {} disconnect() {} };
Object.defineProperty(w.document, 'fonts', { value: { load: async () => [], ready: Promise.resolve(), addEventListener() {}, removeEventListener() {} } });
w.HTMLCanvasElement.prototype.getContext = () => null;
w.Element.prototype.animate = () => ({});
w.Element.prototype.scrollTo = () => {};
w.Element.prototype.scrollIntoView = () => {};
w.structuredClone = structuredClone;
const realRect = w.Element.prototype.getBoundingClientRect;
w.Element.prototype.getBoundingClientRect = function () {
  if (this.classList?.contains('xterm-screen')) return { left: 0, top: 0, right: 640, bottom: 480, width: 640, height: 480, x: 0, y: 0 };
  return realRect.call(this);
};
w.document.createRange = () => ({ setStart() {}, setEnd() {}, getClientRects: () => [{ left: 10, right: 18, top: 0, bottom: 20, width: 8, height: 20 }] });
w.localStorage.setItem('kekenik.settings', JSON.stringify({ version: 2, onboarded: true }));
w.addEventListener('error', (e) => errors.push(String(e.error ?? e.message)));
w.eval(code);

const d = w.document;
const q = (s) => d.querySelectorAll(s).length;
const one = (s) => d.querySelector(s);
let fails = 0;
const chk = (name, cond, extra = '') => { if (!cond) fails++; process.stdout.write(`${cond ? 'PASS' : 'FAIL'}  ${name}${extra !== '' ? `  — ${extra}` : ''}\n`); };
const key = (init, target) => (target ?? d.activeElement ?? d.body).dispatchEvent(new w.KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }));
const paste = (text) => {
  const e = new w.Event('paste', { bubbles: true, cancelable: true });
  e.clipboardData = { getData: () => text };
  one('.xterm').dispatchEvent(e);
};
const settings = () => JSON.parse(w.localStorage.getItem('kekenik.settings') ?? '{}');

await sleep(900);
const ta = one('.xterm-helper-textarea');
chk('terminal booted', !!ta);
ta.focus();
await sleep(50);

// multi-line paste → confirmation (and sanitising)
paste('echo one\necho two\n');
await sleep(60);
chk('multi-line paste opens confirm dialog', /Paste 2 lines\?/.test(one('.modal')?.textContent ?? ''));
one('.modal button[type=submit], .modal .btn-primary')?.click();
await sleep(200);
chk('confirm closes after Paste', q('.modal') === 0);

// run the Persian demo through a real paste
key({ key: 'c', code: 'KeyC', keyCode: 67, ctrlKey: true }, ta); // no selection → interrupt: clears the pasted line
await sleep(150);
paste('persian');
await sleep(60);
key({ key: 'Enter', code: 'Enter', keyCode: 13 }, ta);
await sleep(2500);
ta.focus();
await sleep(60);
const rows = q('.rtl-row');
chk('persian demo → overlay rows exist', rows >= 8, String(rows));
chk('persian demo → status bar RTL chip', q('.sb-rtl') === 1, one('.sb-rtl')?.textContent ?? '');
const dirs = [...d.querySelectorAll('.rtl-row')].map((r) => r.dir);
chk('rows have both directions', dirs.includes('rtl') && dirs.includes('ltr'), [...new Set(dirs)].join(','));
chk('ZWNJ kept in overlay text', [...d.querySelectorAll('.rtl-row')].some((r) => r.textContent.includes('یادداشت\u200cها')));

// Ctrl+Alt+R cycles the paragraph mode
key({ key: 'r', code: 'KeyR', ctrlKey: true, altKey: true }, ta);
await sleep(500);
chk('Ctrl+Alt+R → rtlParagraph = rtl', settings().rtlParagraph === 'rtl', settings().rtlParagraph);
chk('chip label follows', /Force RTL/.test(one('.sb-rtl')?.textContent ?? ''), one('.sb-rtl')?.textContent ?? '');

// select all → right-click copies, clears selection, shows chip; second right-click pastes
key({ key: 'A', code: 'KeyA', ctrlKey: true, shiftKey: true }, ta);
await sleep(60);
one('.pane').dispatchEvent(new w.MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 60 }));
await sleep(120);
chk('right-click with selection shows Copied chip', q('.copy-chip') === 1);
one('.pane').dispatchEvent(new w.MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 60, clientY: 60 }));
await sleep(150);
chk('right-click without selection pastes (multi-line → confirm)', /Paste \d+ lines\?/.test(one('.modal')?.textContent ?? ''), (one('.modal h2, .modal-title')?.textContent ?? '').slice(0, 30));
key({ key: 'Escape' }, one('.modal'));
await sleep(100);

// find bar
ta.focus();
key({ key: 'F', code: 'KeyF', ctrlKey: true, shiftKey: true }, ta);
await sleep(80);
chk('Ctrl+Shift+F opens the find bar', q('.find-bar.is-open') === 1);
const fi = one('.find-input');
fi.value = 'سلام';
fi.dispatchEvent(new w.Event('input', { bubbles: true }));
await sleep(200);
chk('find shows a result count', /\d+ \/ \d+|\d+\+/.test(one('.find-count')?.textContent ?? ''), one('.find-count')?.textContent ?? '');
fi.value = 'zzzzqq';
fi.dispatchEvent(new w.Event('input', { bubbles: true }));
await sleep(150);
chk('find: no results state', one('.find-bar.is-empty') !== null && /No results/.test(one('.find-count')?.textContent ?? ''));
fi.dispatchEvent(new w.KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
await sleep(80);
chk('Esc closes the find bar', q('.find-bar.is-open') === 0);

// palette modes
key({ key: 'P', code: 'KeyP', ctrlKey: true, shiftKey: true }, d.body);
await sleep(200);
const pin = () => one('.pal-input input');
const setQ = async (v) => { pin().value = v; pin().dispatchEvent(new w.Event('input', { bubbles: true })); await sleep(120); };
chk('palette opens', !!pin());
await setQ('split');
chk('fuzzy highlights matches', q('.pal-item mark') > 0, String(q('.pal-item mark')));
await setQ('@');
chk('@ lists tabs/panes', q('.pal-item') >= 1 && /Tab 1/.test(one('.pal-cat')?.textContent ?? ''));
await setQ('%');
chk('% lists profiles', q('.pal-item') >= 2, String(q('.pal-item')));
await setQ('#');
chk('# lists 16 themes', q('.pal-item') >= 16, String(q('.pal-item')));
await setQ('?');
chk('? lists the 6 modes', q('.pal-item') === 6, String(q('.pal-item')));
await setQ(':');
await sleep(250);
chk(': lists settings', q('.pal-item') > 30, String(q('.pal-item')));
await setQ(':rtl');
chk(': search narrows (rtl)', q('.pal-item') >= 3 && q('.pal-item') < 30, String(q('.pal-item')));
await setQ('');
chk('empty query shows Recent/category groups', q('.pal-group') > 0);
key({ key: 'Escape' }, pin());
await sleep(120);
chk('Esc closes palette', q('.pal-input') === 0);
chk('no runtime errors', errors.length === 0, errors.join(' | ').slice(0, 300));
process.stdout.write(fails ? `\n${fails} FAILED\n` : '\nALL PASSED\n');
process.exit(fails ? 1 : 0);
