import { AURORA, BOLD, DIM, ITALIC, RESET, STRIKE, UNDERLINE, INVERSE, bg, bold, c, dim, fg, gradientText, hslToRgb, padEndW, palette, sampleStops } from '../ansi';
import { defaultTheme } from '../../../theme/themes';
import type { CmdCtx, CommandDef } from '../shellTypes';

const LETTERS: Record<string, string[]> = {
  K: ['██╗  ██╗', '██║ ██╔╝', '█████╔╝ ', '██╔═██╗ ', '██║  ██╗', '╚═╝  ╚═╝'],
  E: ['███████╗', '██╔════╝', '█████╗  ', '██╔══╝  ', '███████╗', '╚══════╝'],
  N: ['███╗   ██╗', '████╗  ██║', '██╔██╗ ██║', '██║╚██╗██║', '██║ ╚████║', '╚═╝  ╚═══╝'],
  I: ['██╗', '██║', '██║', '██║', '██║', '╚═╝'],
};

export function bannerText(cols: number): string {
  const word = Array.from('KEKENIK');
  let o = '\r\n';
  if (cols < 58) {
    o += `  ${gradientText('◆ KEKENIK TERMINAL', AURORA, BOLD)}\r\n`;
  } else {
    const rows = Array.from({ length: 6 }, (_, r) => word.map((l) => LETTERS[l][r]).join(''));
    const w = Array.from(rows[0]).length;
    rows.forEach((row, r) => {
      o += '  ' + Array.from(row).map((ch, x) => (ch === ' ' ? ' ' : fg(sampleStops(AURORA, Math.min(1, (x / (w - 1)) * 0.88 + (r / 5) * 0.12))) + ch)).join('') + RESET + '\r\n';
    });
  }
  o += `\r\n  ${dim('Beautiful. Fast. Yours.')}  ${c(palette.faint, '·')}  ${dim('v0.1.0 · web preview, commands are simulated')}\r\n\r\n`;
  const tip = (cmd: string, text: string) => `  ${c(palette.pink, '✦')} ${dim('Type')} ${c(palette.cyan, cmd, BOLD)} ${dim(text)}\r\n`;
  o += tip('help', 'for everything this demo shell can do');
  o += tip('tui', 'for a mouse-driven fullscreen app');
  o += tip('colors', 'to see truecolor, styles and gradients');
  o += tip('flood', 'to push 200k lines through the renderer');
  return o;
}

const plane = (width: number, y: number, lines: number, hueShift = 0): string => {
  let s = '';
  for (let x = 0; x < width; x++) {
    const h = ((x / width) * 360 + hueShift) % 360;
    const top = hslToRgb(h, 0.95, 0.88 - ((y * 2) / (lines * 2)) * 0.76);
    const bot = hslToRgb(h, 0.95, 0.88 - ((y * 2 + 1) / (lines * 2)) * 0.76);
    s += fg(top) + bg(bot) + '▀';
  }
  return s + RESET;
};

function colors(ctx: CmdCtx): void {
  const w = Math.max(24, Math.min(ctx.cols - 4, 72));
  const head = (t: string) => ctx.print(`\n  ${c(palette.pink, t, BOLD)}`);
  head('ANSI 16');
  for (const base of [40, 100]) ctx.print('  ' + Array.from({ length: 8 }, (_, i) => `\x1b[${base + i}m   ${RESET}`).join(''));
  head('ANSI 256');
  const cell = ctx.cols >= 80 ? '  ' : ' ';
  for (let r = 0; r < 6; r++) {
    let line = '  ';
    for (let i = 0; i < 36; i++) line += `\x1b[48;5;${16 + r * 36 + i}m${cell}`;
    ctx.print(line + RESET);
  }
  ctx.print('  ' + Array.from({ length: 24 }, (_, i) => `\x1b[48;5;${232 + i}m${cell}`).join('') + RESET);
  head('Truecolor');
  for (let y = 0; y < 6; y++) ctx.print('  ' + plane(w, y, 6));
  ctx.print('  ' + Array.from({ length: w }, (_, x) => bg(sampleStops(AURORA, x / (w - 1))) + ' ').join('') + RESET);
  ctx.print('  ' + Array.from({ length: w }, (_, x) => bg([Math.round((x / (w - 1)) * 255), Math.round((x / (w - 1)) * 255), Math.round((x / (w - 1)) * 255)]) + ' ').join('') + RESET);
  head('Text styles');
  const s = (code: string, name: string) => `${code}${name}${RESET}`;
  ctx.print(`  ${s(BOLD, 'bold')}  ${s(DIM, 'dim')}  ${s(ITALIC, 'italic')}  ${s(UNDERLINE, 'underline')}  ${s(STRIKE, 'strikethrough')}  ${s(INVERSE, ' inverse ')}  ${s('\x1b[53m', 'overline')}`);
  ctx.print(`  ${s('\x1b[4:3m\x1b[58;2;255;122;198m', 'curly underline')}  ${s('\x1b[4:2m', 'double')}  ${s('\x1b[4:4m', 'dotted')}  ${s('\x1b[4:5m', 'dashed')}  ${s(`${BOLD}${ITALIC}${fg(palette.cyan)}`, 'bold italic cyan')}`);
  ctx.print(`  ${s('\x1b[4:3m\x1b[58;2;255;107;129m' + fg(palette.red), 'error: unexpected token')} ${dim('· squiggles for diagnostics')}`);
  ctx.print();
}

function unicode(ctx: CmdCtx): void {
  const head = (t: string) => ctx.print(`\n  ${c(palette.pink, t, BOLD)}`);
  head('Box drawing');
  ctx.print(`  ${c(palette.cyan, '┌──────────┬──────────┐  ╭──────────╮  ╔══════════╗  ┏━━━━━━━━━━┓')}`);
  ctx.print(`  ${c(palette.cyan, '│  light   │  grid    │  │ rounded  │  ║  double  ║  ┃  heavy   ┃')}`);
  ctx.print(`  ${c(palette.cyan, '└──────────┴──────────┘  ╰──────────╯  ╚══════════╝  ┗━━━━━━━━━━┛')}`);
  head('Blocks & shades');
  ctx.print('  ' + Array.from('░▒▓█▉▊▋▌▍▎▏▀▄▖▗▘▝▚▞').map((ch, i) => fg(sampleStops(AURORA, i / 18)) + ch).join('') + RESET);
  head('Braille');
  ctx.print('  ' + gradientText('⠁⠂⠄⡀⢀⠠⠐⠈ ⣿⣷⣯⣟⡿⢿⣻⣽⣾ ⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏'));
  head('Emoji & symbols');
  ctx.print('  🚀 ✨ 🔥 🎨 🐙 🦀 ⚡ ✅ ❌ ⭐   ★ ☆ ♥ ♦ ♣ ♠ ☀ ☂ ✔ ✘ ➜ ❯ ⌘ ⌥ ⇧');
  head('Wide CJK');
  ctx.print(`  ${c(palette.yellow, '你好，世界')}  ${c(palette.green, 'こんにちは世界')}  ${c(palette.magenta, '안녕하세요')}  ${dim('(2 cells each)')}`);
  head('Combining marks');
  ctx.print('  e\u0301 a\u0308 n\u0303 o\u0302 u\u0308  ·  Z\u0335\u0301a\u0337l\u0336g\u0338o\u0335  ·  ǅ ﬁ ﬂ');
  head('Nerd Font glyphs');
  ctx.print(`  ${c(palette.violet, '\ue0b6')}${bg(palette.violet)}${fg('#ffffff')}  main ${RESET}${c(palette.violet, '\ue0b0')}  \ue0a0 \uf07b \uf015 \uf09b \uf121 \uf17a \uf489 \ue62b \ue73e \ue781 \uf233 \uf0e7 \uf00c \uf071`);
  ctx.print();
}

function persian(ctx: CmdCtx): void {
  const head = (t: string) => ctx.print(`\n  ${c(palette.pink, t, BOLD)}`);
  const sep = c(palette.faint, '│');
  head('1 · Plain Persian');
  ctx.print(`  ${c(palette.cyan, 'سلام دنیا')}`);
  ctx.print('  می\u200cخواهم یک ترمینال زیبا، سریع و رنگارنگ داشته باشم.');
  ctx.print(`  ${c(palette.yellow, '۱۲۳۴۵۶۷۸۹۰')}  ${dim('·')}  1234567890`);
  head('2 · Arabic');
  ctx.print(`  ${c(palette.green, 'مرحبا بالعالم')}  ${dim('·')}  ${c(palette.magenta, 'اللغة العربية جميلة')}`);
  head('3 · Mixed direction');
  ctx.print(`  echo "سلام world ۱۲۳"`);
  ctx.print(`  git commit -m "${c(palette.pink, 'اولین کامیت')}"`);
  ctx.print(`  The word ${c(palette.cyan, 'سلام')} means peace, and ${c(palette.cyan, 'دوست')} means friend.`);
  ctx.print(`  ${c(palette.violet, 'PS C:\\>')} سلام`);
  ctx.print(`  ${c(palette.violet, '$')} echo ${c(palette.green, '"تست ۱۲۳"')} ${dim('# comment')}`);
  head('4 · ZWNJ (نیم‌فاصله)');
  ctx.print('  می\u200cخواهم  ·  نیم\u200cفاصله  ·  کتاب\u200cها  ·  خانه\u200cام  ·  می\u200cروم');
  head('5 · Harakat');
  ctx.print('  السَّلامُ عَلَيْكُم وَرَحْمَةُ اللهِ  ·  کِتاب  ·  مُحَمَّد');
  head('6 · Colour (SGR)');
  const words = 'ترمینال کِکِنیک سریع زیبا و رنگارنگ است'.split(' ');
  const pal = [palette.violet, palette.cyan, palette.pink, palette.green, palette.yellow, palette.blue, palette.magenta];
  ctx.print('  ' + words.map((w, i) => c(pal[i % pal.length], w)).join(' '));
  ctx.print(`  ${c(palette.cyan, 'پررنگ', BOLD)}  \x1b[3mکج\x1b[0m  \x1b[4mزیرخط‌دار\x1b[0m  \x1b[7mمعکوس\x1b[0m  \x1b[2mکم‌رنگ\x1b[0m  \x1b[9mخط‌خورده\x1b[0m`);
  head('7 · Table (box drawing)');
  const rows: [string, string][] = [['نام', 'Name'], ['پوشه', 'Folder'], ['شاخه', 'Branch'], ['ذخیره', 'Save']];
  ctx.print(c(palette.faint, '  ┌──────────┬──────────┐'));
  for (const [fa, en] of rows) ctx.print(`  ${sep} ${padEndW(c(palette.cyan, fa), 9)}${sep} ${padEndW(en, 9)}${sep}`);
  ctx.print(c(palette.faint, '  └──────────┴──────────┘'));
  head('8 · Long line (wraps at the window edge)');
  ctx.print('  ' + 'این یک جملهٔ بسیار طولانی است که برای آزمایش شکستن خط در ترمینال نوشته شده و باید در لبهٔ پنجره به خط بعد برود، بدون آنکه ترتیب کلمات به هم بریزد. '.repeat(2));
  head('9 · Persian + emoji');
  ctx.print('  سلام 👋 دنیا 🌍  ·  ترمینال 🚀 سریع ⚡  ·  ✅ انجام شد');
  head('10 · File names (ls)');
  ctx.print(`  ${c(palette.blue, 'اسناد/', BOLD)}   ${'گزارش.txt'}   ${'یادداشت‌ها.md'}   ${'report-گزارش.csv'}`);
  ctx.print(`  ${dim('$')} cat ~/اسناد/گزارش.txt  ${dim('← try Ctrl+Click: path link')}`);
  head('11 · git log');
  ctx.print(`  ${c(palette.yellow, 'a3f9c21')} ${c(palette.cyan, '(HEAD -> main)')} ${'رفع مشکل نمایش حروف فارسی'}`);
  ctx.print(`  ${c(palette.yellow, '7be40d8')} feat(rtl): add overlay renderer ${dim('— علی')}`);
  ctx.print(`  ${c(palette.yellow, '19c5a77')} ${'اولین کامیت'} ${dim('(2 days ago)')}`);
  ctx.print();
  ctx.print(dim('  Select any line and copy it (Ctrl+Shift+C): the clipboard holds logical-order text, not the visual order.'));
  ctx.print();
}

const LOGO = ['  ▄██▄            ', '    ▀███▄         ', '       ▀███▄      ', '          ▀███▄   ', '          ▄███▀   ', '       ▄███▀      ', '    ▄███▀   ▄▄▄▄▄ ', '  ▀██▀      ▀▀▀▀▀ '];

function neofetch(ctx: CmdCtx): void {
  const wsl = ctx.kind === 'wsl' || ctx.kind === 'custom';
  const shell = { pwsh: 'PowerShell 7.4.2', powershell: 'Windows PowerShell 5.1', cmd: 'cmd.exe 10.0.19045', gitbash: 'bash 5.2.26 (Git Bash)', wsl: 'bash 5.1.16', custom: 'bash 5.1.16' }[ctx.kind];
  const k = (key: string, val: string) => `${c(palette.cyan, key.padEnd(11), BOLD)}${val}`;
  const title = `${gradientText(ctx.shell.user, AURORA, BOLD)}${dim('@')}${gradientText(ctx.shell.host, AURORA, BOLD)}`;
  const info = [
    title, dim('─'.repeat(ctx.shell.user.length + ctx.shell.host.length + 1)),
    k('OS', wsl ? 'Ubuntu 22.04.4 LTS on Windows 10 x86_64' : 'Windows 10 Pro x86_64'),
    k('Host', 'Kekenik Terminal 0.1.0'), k('Kernel', wsl ? '5.15.146.1-microsoft-standard-WSL2' : 'NT 10.0.19045'),
    k('Uptime', '2 hours, 14 mins'), k('Shell', shell), k('Resolution', `${ctx.cols}×${ctx.rows} cells`),
    k('Terminal', 'Kekenik · xterm.js · WebGL'), k('Theme', defaultTheme.name), k('Font', 'JetBrains Mono 14px'),
    k('CPU', 'Ryzen 7 5800X (16) @ 3.8GHz'), k('Memory', '5.2 GiB / 31.9 GiB'), '',
    [0, 1, 2, 3, 4, 5, 6, 7].map((i) => `\x1b[4${i}m   ${RESET}`).join(''),
    [8, 9, 10, 11, 12, 13, 14, 15].map((i) => `\x1b[48;5;${i}m   ${RESET}`).join(''),
  ];
  const showLogo = ctx.cols >= 70;
  ctx.print();
  info.forEach((line, i) => {
    const logo = showLogo ? (LOGO[i] !== undefined ? c(sampleStops(AURORA, i / 7), LOGO[i], BOLD) : ' '.repeat(LOGO[0].length)) : '';
    ctx.print(`  ${logo}  ${line}`);
  });
  ctx.print();
}

const SPIN = '⠋⠙⠹⠸⠼⠴⠦⠧⠇⠏';

async function progress(ctx: CmdCtx): Promise<void> {
  const names = ['Resolving packages', 'Downloading assets', 'Compiling shaders'];
  const rates = [3.4, 1.9, 2.5];
  const w = Math.max(10, Math.min(32, ctx.cols - 46));
  const p = [0, 0, 0];
  ctx.out('\x1b[?25l');
  try {
    for (let step = 0; p.some((v) => v < 100); step++) {
      for (let i = 0; i < 3; i++) p[i] = Math.min(100, p[i] + rates[i] * (0.4 + Math.random() * 1.2));
      const lines = names.map((n, i) => {
        const done = p[i] >= 100;
        const filled = Math.round((p[i] / 100) * w);
        const bar = Array.from({ length: w }, (_, x) => (x < filled ? fg(sampleStops(AURORA, x / (w - 1))) + '█' : fg(palette.faint) + '░')).join('') + RESET;
        const icon = done ? c(palette.green, '✔') : c(palette.cyan, SPIN[step % SPIN.length]);
        return `  ${icon} ${padEndW(n, 20)} ${bar} ${String(Math.floor(p[i])).padStart(3)}%${RESET}`;
      });
      ctx.out((step ? '\x1b[3A\r' : '') + lines.map((l) => l + '\x1b[K\r\n').join(''));
      await ctx.sleep(45);
    }
    ctx.print(`\n  ${c(palette.green, '✔', BOLD)} ${bold('Build finished')} ${dim('in 2.4s · 3 tasks · 0 warnings')}`);
  } finally {
    ctx.out('\x1b[?25h');
  }
}

async function flood(ctx: CmdCtx): Promise<void> {
  const total = 200_000;
  const chunk = 1500;
  const tints = [palette.violet, palette.cyan, palette.pink, palette.green, palette.yellow, palette.blue].map(fg);
  const t0 = performance.now();
  let bytes = 0;
  ctx.print(dim(`  Printing ${total.toLocaleString('en-US')} lines…`));
  for (let n = 0; n < total; n += chunk) {
    let buf = '';
    for (let i = n; i < Math.min(total, n + chunk); i++) {
      buf += `${tints[i % tints.length]}${String(i + 1).padStart(6, '0')}${RESET} ${DIM}│${RESET} the quick brown fox jumps over the lazy dog ${DIM}0x${(i * 2654435761 % 0xffffff).toString(16).padStart(6, '0')}${RESET}\r\n`;
    }
    bytes += buf.length;
    ctx.out(buf);
    await ctx.drain();
    await ctx.sleep(0);
  }
  const secs = (performance.now() - t0) / 1000;
  ctx.print(`\n  ${c(palette.green, '✔', BOLD)} ${bold(`${total.toLocaleString('en-US')} lines`)} ${dim(`in ${secs.toFixed(2)}s · ${(bytes / 1048576 / secs).toFixed(1)} MB/s · ${Math.round(total / secs).toLocaleString('en-US')} lines/s`)}`);
}

export const demoCommands: Record<string, CommandDef> = {
  colors: { desc: '16 / 256 / truecolor test pattern and text styles', group: 'Showcase', run: colors },
  unicode: { desc: 'Box drawing, braille, emoji, wide CJK, Nerd glyphs', group: 'Showcase', run: unicode },
  persian: { desc: 'Persian / Arabic / mixed-direction samples', group: 'Showcase', run: persian },
  neofetch: { desc: 'System card with gradient logo', group: 'Showcase', run: neofetch },
  progress: { desc: 'Animated progress bars and spinners', group: 'Showcase', run: progress },
  flood: { desc: 'Print 200k lines — renderer stress test', group: 'Showcase', run: flood },
};
