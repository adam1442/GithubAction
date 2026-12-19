// Stage 04 checks: pure helpers + real xterm + RtlOverlay inside jsdom. Run via scripts/smoke04.mjs (see HANDOFF).
import { Unicode11Addon } from '@xterm/addon-unicode11';
import { Terminal } from '@xterm/xterm';
import { sanitizePaste, lineCount } from '../src/terminal/clipboard';
import { findLinks } from '../src/terminal/links';
import { hasRtl, mapDigits, paragraphDir } from '../src/terminal/rtl';
import { RtlOverlay } from '../src/terminal/rtlOverlay';
import { defaultTheme } from '../src/theme/themes';
import { toXtermTheme } from '../src/theme/applyTheme';
import { defaultSettings } from '../src/app/settingsSchema';

let fails = 0;
const ok = (name: string, cond: boolean, extra = ''): void => { if (!cond) fails++; console.log(`${cond ? 'PASS' : 'FAIL'}  ${name}${extra ? `  — ${extra}` : ''}`); };
const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));

// ---- pure helpers
ok('hasRtl latin', !hasRtl('hello 123'));
ok('hasRtl persian', hasRtl('سلام'));
ok('hasRtl persian digits only are weak', !hasRtl('۱۲۳'));
ok('hasRtl harakat/arabic', hasRtl('السَّلامُ'));
ok('dir: prompt then persian = ltr', paragraphDir('PS C:\\> سلام', 'auto') === 'ltr');
ok('dir: leading spaces + persian = rtl', paragraphDir('  سلام x', 'auto') === 'rtl');
ok('dir: force-rtl majority', paragraphDir('ab سلام دنیا بزرگ', 'rtl') === 'rtl');
ok('dir: force-rtl minority stays auto', paragraphDir('hello world سلام', 'rtl') === 'ltr');
ok('dir: force ltr', paragraphDir('سلام', 'ltr') === 'ltr');
ok('digits persian', mapDigits('کد 123 و v1.2', 'persian') === 'کد ۱۲۳ و v1.2', mapDigits('کد 123 و v1.2', 'persian'));
ok('digits latin', mapDigits('۱۲۳٤', 'latin') === '1234');
const links = findLinks('see https://a.dev/x?y=1, src/app/main.ts:12:3 ~/اسناد/گزارش.txt C:\\Users\\me\\a.txt:5 and/or');
ok('links url trims comma', links.some((l) => l.kind === 'url' && l.text === 'https://a.dev/x?y=1'));
ok('links relative path:line:col', links.some((l) => l.kind === 'file' && l.path === 'src/app/main.ts' && l.line === 12 && l.col === 3));
ok('links persian path', links.some((l) => l.text === '~/اسناد/گزارش.txt'));
ok('links windows path', links.some((l) => l.path === 'C:\\Users\\me\\a.txt' && l.line === 5));
ok('links ignore and/or', !links.some((l) => l.text.includes('and/or')), JSON.stringify(links.map((l) => l.text)));
const bad = sanitizePaste('a\x1b[201~rm -rf\r\nb\tc\x07\u009bz');
ok('sanitizePaste strips ESC/C0/C1, keeps tab+newline', bad === 'a[201~rm -rf\nb\tcz', JSON.stringify(bad));
ok('lineCount', lineCount('a\nb\n') === 2 && lineCount('a') === 1);

// ---- xterm widths with Persian
const host = document.createElement('div');
document.body.append(host);
const term = new Terminal({ cols: 100, rows: 20, allowProposedApi: true, scrollback: 200, theme: toXtermTheme(defaultTheme, defaultSettings) });
term.open(host);
term.loadAddon(new Unicode11Addon());
term.unicode.activeVersion = '11';
const write = (s: string): Promise<void> => new Promise((r) => term.write(s, r));
const cx = async (s: string): Promise<number> => { await write('\x1b[2J\x1b[H'); await write(s); return term.buffer.active.cursorX; };
ok('width: 7 letters + ZWNJ = 7 cells', (await cx('می\u200cخواهم')) === 7, String(await cx('می\u200cخواهم')));
ok('width: ZWJ is zero width', (await cx('ب\u200dب')) === 2, String(await cx('ب\u200dب')));
ok('width: harakat are zero width', (await cx('کِتاب')) === 4, String(await cx('کِتاب')));
ok('width: dagger alef U+0670', (await cx('ا\u0670')) === 1, String(await cx('ا\u0670')));
ok('width: emoji = 2', (await cx('سلام👋')) === 6, String(await cx('سلام👋')));
await write('\x1b[2J\x1b[H');

// ---- overlay with stubbed geometry (jsdom has no layout)
const screen = host.querySelector('.xterm-screen') as HTMLElement;
screen.getBoundingClientRect = () => ({ left: 0, top: 0, right: 800, bottom: 400, width: 800, height: 400, x: 0, y: 0, toJSON() { return {}; } }) as DOMRect;
document.createRange = () => ({
  setStart() {}, setEnd() {},
  getClientRects: () => [{ left: 10, right: 18, top: 0, bottom: 20, width: 8, height: 20 }],
}) as unknown as Range;
const overlay = new RtlOverlay(term, { enabled: true, shapeInput: true, paragraph: 'auto', altScreen: false, digits: 'keep', fontStack: 'Vazirmatn', drawBoldBright: false });
let active = false;
overlay.onActive = (a) => { active = a; };
await write('plain ascii line\r\n');
await write('  سلام دنیا\r\n');
await write('git commit -m "اولین \x1b[31mکامیت\x1b[0m"\r\n');
await write('PS C:\\> سلام');
await sleep(120);
const rows = [...screen.querySelectorAll<HTMLElement>('.rtl-row')];
ok('overlay: only RTL rows get a layer row (3)', rows.length === 3, String(rows.length));
ok('overlay: active callback fired', active);
ok('overlay: leading-space persian row is rtl', rows[0]?.dir === 'rtl', rows[0]?.dir);
ok('overlay: git row is ltr', rows[1]?.dir === 'ltr');
ok('overlay: red SGR span present', !!rows[1]?.querySelector('span[style*="color"]'));
ok('overlay: text is logical order', (rows[1]?.textContent ?? '') === 'git commit -m "اولین کامیت"', rows[1]?.textContent ?? '');
ok('overlay: prompt row text', (rows[2]?.textContent ?? '').startsWith('PS C:\\> سلام'), rows[2]?.textContent ?? '');
term.select(2, 1, 4);
await sleep(80);
ok('overlay: selection mirrored on spans', !!screen.querySelector('.rtl-row span[style*="linear-gradient"]'));
ok('selection text is logical', term.getSelection().length === 4, term.getSelection());
const sent: string[] = [];
term.onData((d) => sent.push(d));
await write('\x1b[?1049h\x1b[2J\x1b[Hسلام alt');
const WheelEv = (globalThis as unknown as { window: { WheelEvent: typeof WheelEvent } }).window.WheelEvent;
screen.dispatchEvent(new WheelEv('wheel', { deltaY: 120, deltaMode: 0, bubbles: true, cancelable: true }));
screen.dispatchEvent(new WheelEv('wheel', { deltaY: -120, deltaMode: 0, bubbles: true, cancelable: true }));
await sleep(30);
ok('alt-screen wheel without mouse mode → arrow keys (xterm default)', sent.some((d) => /\x1b[\[O][AB]/.test(d)), JSON.stringify(sent));
await sleep(80);
ok('overlay: off in alt screen', screen.querySelectorAll('.rtl-row').length === 0);
await write('\x1b[?1049l');
await sleep(80);
ok('overlay: back on after leaving alt screen', screen.querySelectorAll('.rtl-row').length === 3, String(screen.querySelectorAll('.rtl-row').length));
overlay.dispose();
ok('overlay: dispose removes layer', !screen.querySelector('.rtl-layer'));
// ---- cost of a full overlay pass with 50 RTL rows (jsdom is several times slower than Chrome; check: < 60 ms here, target < 2 ms in Chrome)
const big = document.createElement('div');
document.body.append(big);
const t50 = new Terminal({ cols: 120, rows: 50, allowProposedApi: true, scrollback: 0, theme: toXtermTheme(defaultTheme, defaultSettings) });
t50.open(big);
const screen50 = big.querySelector('.xterm-screen') as HTMLElement;
screen50.getBoundingClientRect = () => ({ left: 0, top: 0, right: 960, bottom: 1000, width: 960, height: 1000, x: 0, y: 0, toJSON() { return {}; } }) as DOMRect;
const ov50 = new RtlOverlay(t50, { enabled: true, shapeInput: true, paragraph: 'auto', altScreen: false, digits: 'keep', fontStack: 'Vazirmatn', drawBoldBright: false });
let lines = '';
for (let i = 0; i < 49; i++) lines += `\x1b[3${1 + (i % 6)}mسلام دنیا ${i}\x1b[0m این یک خط آزمایشی است with some English ۱۲۳ and \x1b[1mbold\x1b[0m\r\n`;
await new Promise<void>((r) => t50.write(lines, r));
await sleep(100);
const pass = (ov50 as unknown as { process(a: number, b: number): void }).process.bind(ov50);
(ov50 as unknown as { invalidate(): void }).invalidate();
const t0 = performance.now();
pass(0, 49);
const dtCold = performance.now() - t0;
const t1 = performance.now();
pass(0, 49);
const dtWarm = performance.now() - t1;
ok(`overlay pass, 50 RTL rows: cold ${dtCold.toFixed(1)} ms, cached ${dtWarm.toFixed(1)} ms (jsdom)`, dtCold < 60 && ov50.rowCount === 49, `rows=${ov50.rowCount}`);
ov50.dispose();
console.log(fails ? `\n${fails} FAILED` : '\nALL PASSED');
(globalThis as unknown as { __done: number }).__done = fails;
