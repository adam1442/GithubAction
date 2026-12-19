import { BOLD, RESET, at, bg, c, dim, fg, hex, palette, padEndW, sampleStops, strWidth, type RGB } from '../ansi';
import type { CommandDef, InputToken } from '../shellTypes';

interface Hit { x: number; y: number; w: number; h: number; id: string }

const MENU = [
  { label: 'Overview', icon: '\uf080' },
  { label: 'Projects', icon: '\uf07b' },
  { label: 'Settings', icon: '\uf013' },
  { label: 'About', icon: '\uf05a' },
];
const PROJECTS: [string, string, string][] = [
  ['kekenik-terminal', 'TypeScript', '3 changes'], ['aurora-ui', 'TypeScript', 'clean'], ['dotfiles', 'Lua', 'clean'], ['persian-shaper', 'Rust', '1 change'],
  ['midnight-theme', 'CSS', 'clean'], ['conpty-notes', 'Markdown', 'clean'], ['glyph-atlas', 'Rust', '2 changes'], ['vazirmatn-demo', 'HTML', 'clean'],
  ['webgl-playground', 'TypeScript', 'clean'], ['shell-integration', 'PowerShell', '1 change'], ['palette-kit', 'TypeScript', 'clean'], ['release-tools', 'Go', 'clean'],
];
const CHECKS = ['Font ligatures', 'GPU rendering (WebGL)', 'Persian shaping', 'Blinking cursor'];
const RADIOS = ['Bar', 'Block', 'Underline'];
const SPARK = '▁▂▃▄▅▆▇█';

const ENTER = '\x1b[?1049h\x1b[?25l\x1b[?1000h\x1b[?1003h\x1b[?1006h';
const LEAVE = '\x1b[?1006l\x1b[?1003l\x1b[?1000l\x1b[?25h\x1b[?1049l';

const SEL_BG = '#2a2f5c';
const HOVER_BG = '#1d2140';
const dark = (col: string): RGB => { const [r, g, b] = hex(col); return [Math.round(r * 0.32 + 12 * 0.68), Math.round(g * 0.32 + 14 * 0.68), Math.round(b * 0.32 + 22 * 0.68)]; };

export const tuiCommand: CommandDef = {
  desc: 'Mouse-driven fullscreen demo (click, hover, wheel · q quits)', group: 'Showcase',
  run: (ctx) => new Promise<number>((resolve) => {
    const st = { sel: 0, hover: '', checks: [true, true, false, true], radio: 0, scroll: 0, proj: 0, msg: 'Click anything, hover, scroll the wheel — or use ↑ ↓', mouse: 'waiting for mouse' };
    let cols = ctx.cols;
    let rows = ctx.rows;
    let hits: Hit[] = [];

    const box = (x: number, y: number, w: number, h: number, title: string, color: string = palette.faint): string => {
      let o = at(x, y) + fg(color) + '╭─ ' + RESET + c(palette.cyan, title, BOLD) + fg(color) + ' ' + '─'.repeat(Math.max(0, w - strWidth(title) - 6)) + '╮';
      for (let i = 1; i < h - 1; i++) o += at(x, y + i) + fg(color) + '│' + at(x + w - 1, y + i) + '│';
      return o + at(x, y + h - 1) + fg(color) + '╰' + '─'.repeat(w - 2) + '╯' + RESET;
    };
    const bar = (pct: number, w: number): string => {
      const filled = Math.round((pct / 100) * w);
      return Array.from({ length: w }, (_, i) => (i < filled ? fg(sampleStops([hex(palette.violet), hex(palette.cyan), hex(palette.pink)], i / Math.max(1, w - 1))) + '█' : fg(palette.faint) + '░')).join('') + RESET;
    };
    const row = (x: number, y: number, w: number, id: string, text: string, selected: boolean): string => {
      hits.push({ x, y, w, h: 1, id });
      const hot = st.hover === id;
      const back = selected ? bg(SEL_BG) : hot ? bg(HOVER_BG) : '';
      return at(x, y) + back + (selected ? fg(palette.violet) + '▎' + RESET + back : ' ') + fg(selected || hot ? '#ffffff' : palette.text) + (selected ? BOLD : '') + padEndW(text, w - 1) + RESET;
    };

    const header = (): string => {
      const left = ' ◆ KEKENIK · mouse demo';
      const right = `${st.mouse} `;
      const gap = Math.max(1, cols - left.length - right.length);
      const text = Array.from(left + ' '.repeat(gap) + right).slice(0, cols);
      return at(1, 1) + text.map((ch, x) => bg(sampleStops([dark(palette.violet), dark(palette.cyan), dark(palette.pink)], x / Math.max(1, cols - 1))) + fg(x < left.length ? '#ffffff' : palette.text) + (x < left.length ? BOLD : '') + ch).join('') + RESET;
    };

    const footer = (): string => {
      const hint = 'q quit · ↑↓ navigate · click · wheel';
      return at(1, rows) + fg(palette.green) + ' ● ' + RESET + fg(palette.text) + st.msg.slice(0, Math.max(0, cols - hint.length - 6)) + RESET + at(Math.max(1, cols - hint.length), rows) + dim(hint);
    };

    const content = (x: number, y: number, w: number, h: number): string => {
      let o = '';
      const ix = x + 3;
      const iw = w - 6;
      const iy = y + 2;
      if (st.sel === 0) {
        o += at(ix, iy) + dim('System at a glance');
        [['CPU', 37], ['GPU', 62], ['Memory', 48], ['Disk', 81]].forEach(([n, v], i) => {
          o += at(ix, iy + 2 + i * 2) + c(palette.cyan, padEndW(String(n), 8)) + bar(Number(v), Math.max(8, Math.min(36, iw - 16))) + ` ${String(v).padStart(3)}%`;
        });
        const data = Array.from({ length: Math.min(iw - 12, 40) }, (_, i) => SPARK[Math.round((Math.sin(i / 3) * 0.5 + 0.5) * 7 * (0.55 + 0.45 * Math.sin(i / 7 + 1)))] ?? '▁');
        o += at(ix, iy + 11) + c(palette.cyan, padEndW('Network', 8)) + data.map((ch, i) => fg(sampleStops([hex(palette.violet), hex(palette.pink)], i / data.length)) + ch).join('') + RESET;
      } else if (st.sel === 1) {
        const visible = Math.max(1, h - 5);
        const max = Math.max(0, PROJECTS.length - visible);
        st.scroll = Math.min(Math.max(0, st.scroll), max);
        o += at(ix, iy) + dim(padEndW('Project', 22) + padEndW('Language', 13) + 'State');
        PROJECTS.slice(st.scroll, st.scroll + visible).forEach(([n, l, s], i) => {
          const idx = st.scroll + i;
          o += row(ix - 1, iy + 1 + i, iw + 1, `proj:${idx}`, ` ${'\uf07b'} ${padEndW(n, 19)}${padEndW(l, 13)}${s}`, st.proj === idx);
        });
        const thumb = Math.round((st.scroll / Math.max(1, max)) * (visible - 1));
        for (let i = 0; i < visible; i++) o += at(x + w - 2, iy + 1 + i) + (i === thumb ? fg(palette.violet) + '┃' : fg(palette.faint) + '│') + RESET;
      } else if (st.sel === 2) {
        CHECKS.forEach((label, i) => {
          const id = `check:${i}`;
          hits.push({ x: ix, y: iy + i * 2, w: iw, h: 1, id });
          const on = st.checks[i];
          o += at(ix, iy + i * 2) + (on ? fg(palette.green) + '[✔] ' : fg(palette.dim) + '[ ] ') + (st.hover === id ? bg(HOVER_BG) + fg('#ffffff') : fg(palette.text)) + padEndW(label, 26) + RESET;
        });
        const ry = iy + CHECKS.length * 2 + 1;
        o += at(ix, ry) + dim('Cursor style');
        let rx = ix;
        RADIOS.forEach((label, i) => {
          const id = `radio:${i}`;
          const text = `(${st.radio === i ? '●' : ' '}) ${label}`;
          hits.push({ x: rx, y: ry + 1, w: text.length + 2, h: 1, id });
          o += at(rx, ry + 1) + (st.radio === i ? fg(palette.pink) : st.hover === id ? fg('#ffffff') : fg(palette.text)) + text + RESET;
          rx += text.length + 3;
        });
        const by = ry + 3;
        [['apply', ' Apply ', palette.violet], ['reset', ' Reset ', palette.faint]].forEach(([id, text, col], i) => {
          const bx = ix + i * 11;
          hits.push({ x: bx, y: by, w: text.length, h: 1, id: `btn:${id}` });
          const hot = st.hover === `btn:${id}`;
          o += at(bx, by) + bg(hot ? col : dark(col)) + fg(hot ? '#0c0e16' : '#ffffff') + BOLD + text + RESET;
        });
      } else {
        const lines = ['Kekenik Terminal', '', 'This fullscreen app runs in the alternate screen', 'and talks to the shell through SGR mouse reporting:', '', '  ESC[?1000h  button events', '  ESC[?1003h  motion / hover events', '  ESC[?1006h  SGR coordinates (no 223-col limit)', '', 'Everything here is plain ANSI — no web UI involved.'];
        lines.slice(0, h - 4).forEach((l, i) => { o += at(ix, iy + i) + (i === 0 ? c(palette.pink, l, BOLD) : i > 4 && i < 8 ? c(palette.cyan, l) : fg(palette.text) + l) + RESET; });
      }
      return o;
    };

    const frame = (): string => {
      hits = [];
      if (cols < 56 || rows < 16) return '\x1b[H\x1b[2J' + at(2, 2) + c(palette.yellow, 'Terminal too small — enlarge the window or press q');
      let o = '\x1b[H\x1b[2J' + header();
      const h = rows - 3;
      o += box(2, 3, 22, h, 'Menu');
      MENU.forEach((m, i) => { o += row(4, 5 + i * 2, 18, `menu:${i}`, ` ${m.icon}  ${m.label}`, st.sel === i); });
      o += box(26, 3, cols - 26, h, MENU[st.sel].label, palette.panel2);
      o += content(26, 3, cols - 26, h);
      return o + footer();
    };

    const draw = () => ctx.out(frame());
    const hitAt = (x: number, y: number): string => hits.find((hh) => x >= hh.x && x < hh.x + hh.w && y >= hh.y && y < hh.y + hh.h)?.id ?? '';

    const activate = (id: string) => {
      const [kind, arg] = id.split(':');
      const n = Number(arg);
      if (kind === 'menu') { st.sel = n; st.msg = `Opened ${MENU[n].label}`; }
      else if (kind === 'check') { st.checks[n] = !st.checks[n]; st.msg = `${CHECKS[n]}: ${st.checks[n] ? 'on' : 'off'}`; }
      else if (kind === 'radio') { st.radio = n; st.msg = `Cursor style → ${RADIOS[n]}`; }
      else if (kind === 'btn') st.msg = arg === 'apply' ? 'Settings applied ✔' : 'Settings reset to defaults';
      else if (kind === 'proj') { st.proj = n; st.msg = `Selected ${PROJECTS[n][0]} — ${PROJECTS[n][2]}`; }
      else return;
      draw();
    };

    const cleanup = () => { release(); offResize(); ctx.out(LEAVE); resolve(0); };

    const onToken = (t: InputToken) => {
      if (t.t === 'char') {
        if (t.ch === 'q' || t.ch === 'Q') return cleanup();
        if (t.ch >= '1' && t.ch <= '4') { st.sel = Number(t.ch) - 1; draw(); }
        if (t.ch === 'j' || t.ch === 'k') { st.sel = Math.min(3, Math.max(0, st.sel + (t.ch === 'j' ? 1 : -1))); draw(); }
        return;
      }
      if (t.t === 'key') {
        if (t.key === 'escape' || (t.ctrl && t.key === 'c')) return cleanup();
        if (t.key === 'up' || t.key === 'down') { st.sel = Math.min(3, Math.max(0, st.sel + (t.key === 'down' ? 1 : -1))); draw(); }
        if (t.key === 'pagedown' || t.key === 'pageup') { st.scroll += t.key === 'pagedown' ? 5 : -5; draw(); }
        return;
      }
      if (t.t !== 'mouse') return;
      const button = t.btn & 3;
      const motion = (t.btn & 32) !== 0;
      const wheel = (t.btn & 64) !== 0;
      const hit = hitAt(t.x, t.y);
      if (wheel) {
        st.mouse = `wheel ${button === 0 ? '↑' : '↓'} @ ${t.x},${t.y}`;
        if (st.sel === 1) st.scroll += button === 0 ? -2 : 2;
        else st.sel = Math.min(3, Math.max(0, st.sel + (button === 0 ? -1 : 1)));
        draw();
      } else if (motion) {
        st.mouse = `move @ ${t.x},${t.y}`;
        if (hit !== st.hover) { st.hover = hit; draw(); } else ctx.out(header());
      } else if (t.press) {
        st.mouse = `click ${['left', 'middle', 'right'][button] ?? 'other'} @ ${t.x},${t.y}`;
        if (button === 0 && hit) activate(hit); else { st.msg = `${st.mouse} (nothing here)`; draw(); }
      }
    };

    const release = ctx.capture(onToken);
    const offResize = ctx.onResize((cc, rr) => { cols = cc; rows = rr; draw(); });
    ctx.out(ENTER);
    draw();
  }),
};
