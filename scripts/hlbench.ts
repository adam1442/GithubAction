import { HL_CATEGORIES, defaultSettings } from '../src/app/settingsSchema';
import { scanText } from '../src/terminal/highlightRules';

const on = defaultSettings.highlight.categories;
const sample = [
  'src/theme/themes.ts:48:17 - warning TS6133: \'deriveUi\' is declared but its value is never read.',
  'error: process "tsc" exited with code 2 (see https://kekenik.dev/docs/build#TS2345)',
  '2026-03-14T09:41:29Z GET /api/users?limit=20 200 12ms from 192.168.1.14',
  'dist/assets/index-C81x0LmZ.js   412.77 kB │ gzip: 131.05 kB',
  'Build completed successfully  (cache hit 87%, HEAD 3f9a1c2d) $HOME --watch',
  '{"level":"info","msg":"retry scheduled","attempt":2,"delay":"2s","trace":"a91f03c"}',
  '+  const theme = getTheme(id) ?? defaultTheme;',
  'drwxr-xr-x  4 kekenik kekenik 4096 Mar 14 09:41 node_modules',
  'On branch main. Your branch is up to date with \'origin/main\'.',
  'plain prose line without anything special in it at all, just words and spaces',
];
const lines: string[] = [];
for (let i = 0; i < 100; i++) lines.push(sample[i % sample.length]);

for (let i = 0; i < 300; i++) for (const l of lines) scanText(l, on); // warm-up (JIT)
const N = 500;
const t0 = performance.now();
let found = 0;
for (let i = 0; i < N; i++) for (const l of lines) found += scanText(l, on).length;
const per100 = (performance.now() - t0) / N;
console.log(`scanText: ${per100.toFixed(3)} ms per 100 lines (${(found / N).toFixed(0)} matches/100 lines, ${HL_CATEGORIES.length} categories)`);

const show = (l: string): void => { const m = scanText(l, on); console.log(m.map((x) => `${l.slice(x.start, x.end)}→${x.key}`).join(' | ') || '(none)'); };
for (const l of [sample[0], sample[1], sample[2], sample[4], sample[5], sample[6], sample[8], sample[9]]) show(l);
