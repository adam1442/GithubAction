import { themes } from '../src/theme/themes';
import { contrast, readableOn } from '../src/theme/color';
let bad = 0;
for (const t of themes) {
  const bg = t.terminal.background;
  const fg = contrast(t.terminal.foreground, bg);
  const issues: string[] = [];
  if (fg < 7) issues.push(`fg ${fg.toFixed(2)}`);
  t.terminal.ansi.forEach((c, i) => {
    if (i === 0 || i === 8 || i === 7 && t.type === 'light') return; // black / bright black / light-theme white are structural
    const r = contrast(c, bg);
    if (r < 3) issues.push(`ansi${i} ${c} ${r.toFixed(2)}`);
  });
  for (const k of ['text2', 'text3'] as const) {
    const shown = readableOn(t.ui[k], [t.ui.bg1, t.ui.bg2, t.ui.bg3]);
    const worst = Math.min(...[t.ui.bg1, t.ui.bg2, t.ui.bg3].map((b) => contrast(shown, b)));
    if (worst < 4.5) issues.push(`${k} ${worst.toFixed(2)} (after clamp)`);
  }
  if (t.terminal.ansi.length !== 16) issues.push('ansi length');
  console.log(t.id.padEnd(20), fg.toFixed(1).padStart(5), issues.join(' | ') || 'ok');
  bad += issues.length;
}
console.log('issues:', bad);
