// Stage 05 UI smoke (jsdom): git status bar / tab chip / Source Control panel / diff viewer / history / branch switcher / OSC state.
// Setup: npm i --no-save jsdom && npx esbuild src/main.ts --bundle --format=iife --outfile=/tmp/smoke.js --loader:.css=empty --loader:.woff2=empty --define:import.meta.env.DEV=false && node scripts/smoke05ui.mjs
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
const text = (s) => one(s)?.textContent ?? '';
let fails = 0;
const chk = (name, cond, extra = '') => { if (!cond) fails++; process.stdout.write(`${cond ? 'PASS' : 'FAIL'}  ${name}${extra !== '' ? `  — ${extra}` : ''}\n`); };
const key = (init, target) => (target ?? d.body).dispatchEvent(new w.KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }));
const click = (el) => el?.dispatchEvent(new w.MouseEvent('click', { bubbles: true, cancelable: true }));
const rowByName = (name) => [...d.querySelectorAll('.gf')].find((r) => r.querySelector('.gf-name')?.textContent === name);
const paste = (t) => { const e = new w.Event('paste', { bubbles: true, cancelable: true }); e.clipboardData = { getData: () => t }; one('.xterm').dispatchEvent(e); };
const screen = () => [...d.querySelectorAll('.xterm-rows > div')].map((r) => r.textContent).join('\n');
const enter = (ta) => key({ key: 'Enter', code: 'Enter', keyCode: 13 }, ta);

await sleep(1200);
chk('terminal booted', !!one('.xterm-helper-textarea'));
chk('status bar git segment', q('.sb-git') === 1, text('.sb-git'));
chk('segment shows branch + ahead 2', /main/.test(text('.sb-git')) && /↑2/.test(text('.sb-git')));
chk('segment shows conflict, modified, staged, new counts', q('.gc.is-conflict') === 1 && q('.gc.is-mod') === 1 && q('.gc.is-staged') === 1 && q('.gc.is-new') === 1, [...d.querySelectorAll('.sb-git .gc')].map((e) => e.textContent).join(' '));
chk('tab chip with conflict dot', q('.tab-git .gdot.is-conflict') === 1, text('.tab-git'));
chk('no spinner while idle', q('.tab-spin') === 0);

key({ key: 'G', code: 'KeyG', keyCode: 71, ctrlKey: true, shiftKey: true });
await sleep(500);
chk('Ctrl+Shift+G opens the dock', q('.gdock') === 1 && q('.gp') === 1);
chk('panel header shows repo + branch', /kekenik-terminal/.test(text('.gp-head')) && /main/.test(text('.chip.is-branch')));
chk('sections rendered', ['Conflicts', 'Staged Changes', 'Changes', 'Untracked'].every((t) => text('.gp-scroll').includes(t)), [...d.querySelectorAll('.gs-title')].map((e) => e.textContent).join('|'));
chk('stash chip', q('.gp-chips .chip') >= 3);

// stage an untracked file through the panel
click(rowByName('ideas.md')?.querySelector('[aria-label="Stage"]'));
await sleep(250);
chk('staging updates status bar (new 3→2, staged 3→4)', /\?2/.test(text('.sb-git')) && /✚4/.test(text('.sb-git')), text('.sb-git'));
// mark the conflict resolved
click(rowByName('commands.ts')?.querySelector('[aria-label="Mark resolved"]'));
await sleep(250);
chk('conflict resolved → chip gone, tab dot dirty', q('.gc.is-conflict') === 0 && q('.tab-git .gdot.is-dirty') === 1);
// commit
const ta = one('.cb-area');
ta.value = 'Add palette and shell integration';
ta.dispatchEvent(new w.Event('input', { bubbles: true }));
await sleep(60);
chk('commit gauge shows subject length', /Subject 33/.test(text('.cg-text')), text('.cg-text'));
chk('commit button enabled', !one('.cb-actions .gbtn.is-primary').disabled);
click(one('.cb-actions .gbtn.is-primary'));
await sleep(300);
chk('commit (merge) → ahead 7 incl. merged feature commits, staged cleared', /↑7/.test(text('.sb-git')) && q('.gc.is-staged') === 0, text('.sb-git'));
chk('commit → success toast', /Committed/.test(text('.toasts')));
chk('commit → merge chip gone', ![...d.querySelectorAll('.gp-chips .chip')].some((c) => /merge/i.test(c.textContent)));

// terminal agrees
const xta = one('.xterm-helper-textarea');
xta.focus();
paste('git status');
await sleep(40);
enter(xta);
await sleep(700);
chk('mock `git status` agrees with the panel', /ahead of 'origin\/main' by 7 commits/.test(screen()), screen().split('\n').filter((l) => /ahead|branch/i.test(l)).slice(-2).join(' / '));
// typed command from the panel
click(one('[aria-label="Push"]'));
await sleep(900);
chk('Push button types `git push` into the terminal', /git push/.test(screen()) && /main -> main/.test(screen()));
chk('after push, ahead arrow disappears (refresh on OSC 133;D)', !/↑/.test(text('.sb-git')), text('.sb-git'));

// running spinner
paste('build');
await sleep(30);
enter(xta);
await sleep(350);
chk('tab spinner exists while a command runs (OSC 133;C)', q('.tab-spin') === 1);
await sleep(4500);
chk('spinner disappears after 133;D', q('.tab-spin') === 0);

// history
click([...d.querySelectorAll('.gp-tabs button')].find((b) => /History/.test(b.textContent)));
await sleep(300);
chk('history list renders virtualised rows with graph', q('.gh-row') > 8 && q('.gh-graph') === q('.gh-row'), `${q('.gh-row')} rows`);
chk('history shows merge nodes + HEAD pill + remote pill', q('.node.is-merge') > 0 && q('.pill.is-head') >= 1 && q('.pill.is-remote') >= 1);
click([...d.querySelectorAll('.gh-row')].find((r) => /Tune Midnight/.test(r.textContent)));
await sleep(250);
chk('commit detail opens with changed files', q('.gcd') === 1 && q('.gcd .gf') >= 1, text('.gcd-subject'));
click(one('.gcd-back'));
await sleep(100);
click([...d.querySelectorAll('.gp-tabs button')].find((b) => /Changes/.test(b.textContent)));
await sleep(150);

// diff viewer
click(rowByName('TerminalView.ts')?.querySelector('.gf-main'));
await sleep(300);
chk('diff viewer opens', q('.gd') === 1 && q('.gd-hunk') >= 1, text('.gd-path'));
chk('diff has +/- lines and syntax tokens', q('.gd-line.is-add') >= 1 && q('.tk-kw, .tk-str, .tk-fn') >= 1);
key({ key: 'm', code: 'KeyM' }, one('.gd'));
await sleep(100);
chk('m toggles side-by-side', q('.gd-pair') >= 1);
key({ key: 'Escape', code: 'Escape' }, one('.gd'));
await sleep(100);
chk('Esc closes diff', q('.gd') === 0);
click(rowByName('DESIGN_SYSTEM.md')?.querySelector('.gf-main'));
await sleep(300);
chk('word-level highlights', q('.gd .dw') >= 2, `${q('.gd .dw')}`);
chk('Persian line renders as DOM text', /سلام/.test(text('.gd-body')));
key({ key: 'Escape', code: 'Escape' }, one('.gd'));
await sleep(80);
click(rowByName('glyph-table.json')?.querySelector('.gf-main'));
await sleep(500);
chk('huge diff is virtualised', q('.gd-row') > 20 && q('.gd-row') < 400 && /virtualised/.test(text('.gd-foot')), `${q('.gd-row')} DOM rows`);
key({ key: 'Escape', code: 'Escape' }, one('.gd'));
await sleep(80);

// branch switcher
click(one('.sb-git'));
await sleep(400);
chk('branch switcher opens with local + remote groups', q('.bs') === 1 && q('.bs-group') === 2 && q('.bs-item') >= 6, `${q('.bs-item')} items`);
const inp = one('.bs-search input');
inp.value = 'persian';
inp.dispatchEvent(new w.Event('input', { bubbles: true }));
await sleep(80);
chk('fuzzy filter narrows the list', q('.bs-item') >= 1 && q('.bs-item') <= 3, [...d.querySelectorAll('.bs-name')].map((e) => e.textContent).join(','));
key({ key: 'Enter', code: 'Enter' }, one('.bs'));
await sleep(400);
chk('checkout via switcher → status bar + toast', /fix\/persian-shaping/.test(text('.sb-git')) && /Switched to/.test(text('.toasts')), text('.sb-git'));
chk('switcher closed', q('.bs') === 0);

paste('git branch');
await sleep(40);
enter(xta);
await sleep(500);
chk('mock `git branch` marks the switched branch', /\* fix\/persian-shaping/.test(screen()));


// palette: git commands + settings rows
key({ key: 'P', code: 'KeyP', ctrlKey: true, shiftKey: true }, d.body);
await sleep(300);
const pin = () => one('.pal-input input');
const setQ = async (v) => { pin().value = v; pin().dispatchEvent(new w.Event('input', { bubbles: true })); await sleep(200); };
await setQ('git');
const items = () => [...d.querySelectorAll('.pal-item')].map((e) => e.textContent).join('|');
chk('palette lists git commands', /Toggle Source Control panel/.test(items()) && /Stage all changes/.test(items()) && /Switch branch/.test(items()) && /Copy branch name/.test(items()), `${q('.pal-item')} items`);
await setQ(':git');
await sleep(200);
chk('settings search finds the Git section rows', /Git integration/.test(items()) && /Path to git executable/.test(items()) && /Default diff layout/.test(items()), `${q('.pal-item')} items`);
key({ key: 'Escape', code: 'Escape' }, pin());
await sleep(100);

chk('no console/window errors', errors.length === 0, errors.join(' | '));
process.stdout.write(fails ? `\n${fails} FAILED\n` : '\nall passed\n');
process.exit(fails ? 1 : 0);
