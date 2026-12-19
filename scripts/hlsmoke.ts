// Highlighter runtime check inside jsdom (bundle with esbuild first, see scripts/smoke03.mjs header).
import { Terminal } from '@xterm/xterm';
import { defaultSettings } from '../src/app/settingsSchema';
import { SemanticHighlighter } from '../src/terminal/semanticHighlighter';
import { defaultTheme } from '../src/theme/themes';

const g = globalThis as unknown as { __hl: unknown };
const sleep = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));
const host = document.createElement('div');
document.body.append(host);
const term = new Terminal({ cols: 100, rows: 30, allowProposedApi: true, scrollback: 500 });
term.open(host);
const made: { x?: number; width?: number; fg?: string; line: number; disposed: boolean }[] = [];
const orig = term.registerDecoration.bind(term);
term.registerDecoration = (o) => {
  const d = orig(o);
  if (d) { const rec = { x: o.x, width: o.width, fg: o.foregroundColor, line: o.marker.line, disposed: false }; made.push(rec); d.onDispose(() => { rec.disposed = true; }); }
  return d;
};
const hl = new SemanticHighlighter(term);
hl.configure({ settings: defaultSettings.highlight, theme: defaultTheme, vibrant: false });
hl.setVisible(true);
const write = (s: string): Promise<void> => new Promise((r) => term.write(s, r));

await write('src/main.ts:12:3 - error TS2345: bad thing at 192.168.1.14 in 12ms\r\n');
await write('\x1b[31merror\x1b[0m already red /usr/bin/zsh\r\n');
await write('GET /api/users 404 from 10.0.0.7\r\n');
await write('+ added line\r\n');
await sleep(80);
const live = made.filter((m) => !m.disposed);
const byLine = (n: number): typeof made => live.filter((m) => m.line === n);
const out = (k: string, v: unknown): void => { process.stdout.write(`${k.padEnd(40)} ${JSON.stringify(v)}\n`); };
out('decorations line0 (path/error/ip/num)', byLine(0).map((m) => [m.x, m.width]));
out('line1: red SGR "error" untouched, path coloured', byLine(1).map((m) => [m.x, m.width]));
out('line2 http 404 → warn colour', byLine(2).map((m) => m.fg));
out('line3 diff + whole line', byLine(3).map((m) => [m.x, m.width]));
const before = made.length;
await write('\x1b[?1049h\x1b[H alt screen error 404 /tmp/x\r\n');
await sleep(80);
out('alt screen: all cleared, none added', [made.filter((m) => !m.disposed).length, made.length - before]);
await write('\x1b[?1049l');
await sleep(80);
out('back to normal: re-decorated', made.filter((m) => !m.disposed).length > 0);
// flood + cap + perf
const t0 = performance.now();
let blob = '';
for (let i = 0; i < 2000; i++) blob += `2026-03-14T09:41:${String(i % 60).padStart(2, '0')}Z INFO served /api/item/${i} 200 ${i % 90}ms from 10.0.${i % 255}.7 "ok" commit 3f9a1c${i % 10}d\r\n`;
await write(blob);
await sleep(120);
const t1 = performance.now();
out('after 2000-line flood: live decorations (cap-bounded)', made.filter((m) => !m.disposed).length);
out('flood processed in ms (parse + one pass)', Math.round(t1 - t0 - 120));
let plain = '';
for (let i = 0; i < 30; i++) plain += `src/app/file${i}.ts:${i + 1}:5 - warning: value ${i * 7} took ${i}ms at 10.0.0.${i} "${i}" --flag\r\n`;
await write('\x1b[2J\x1b[H' + plain);
hl.configure({ settings: { ...defaultSettings.highlight }, theme: defaultTheme, vibrant: false }); // new identity → cache cleared
const pass = (hl as unknown as { pass(): void }).pass.bind(hl);
const p0 = performance.now();
pass();
const first = performance.now() - p0;
const p1 = performance.now();
pass();
out('full viewport pass: cold / cached (ms, 30 rows × 100 cols)', [+first.toFixed(2), +(performance.now() - p1).toFixed(3)]);
hl.dispose();
out('after dispose: live decorations', made.filter((m) => !m.disposed).length);
g.__hl = true;
process.exit(0);
