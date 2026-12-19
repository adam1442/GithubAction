import { BOLD, RESET, bold, c, dim, fg, bg, padEndW, padStartW, palette, strWidth } from '../ansi';
import { fakeFs, HOME, type FsNode } from '../fakeFs';
import type { CmdCtx, CommandDef } from '../shellTypes';
import { defaultTheme } from '../../../theme/themes';
import { streamBigLog, streamGarbage } from './streams';

const EXT: Record<string, [string, string]> = {
  ts: ['\ue628', palette.blue], tsx: ['\ue7ba', palette.cyan], js: ['\ue60c', palette.yellow], json: ['\ue60b', palette.yellow],
  md: ['\ue73e', palette.magenta], txt: ['\uf15c', palette.text], png: ['\uf1c5', palette.pink], svg: ['\uf1c5', palette.pink],
  zip: ['\uf1c6', palette.red], exe: ['\uf17a', palette.green], sh: ['\uf489', palette.green], css: ['\ue749', palette.blue],
  html: ['\ue736', palette.orange], csv: ['\uf1c3', palette.green], lua: ['\ue620', palette.blue],
};

function look(node: FsNode): { icon: string; color: string; attr: string } {
  if (node.type === 'dir') return { icon: node.name === '.git' ? '\ue5fb' : '\uf07b', color: palette.blue, attr: BOLD };
  const ext = node.name.split('.').pop() ?? '';
  const [icon, color] = node.name.includes('.') ? EXT[ext] ?? ['\uf016', palette.text] : ['\uf016', palette.text];
  return { icon, color: node.name.startsWith('.') ? palette.dim : node.exec ? palette.green : color, attr: node.exec ? BOLD : '' };
}

const label = (n: FsNode): string => { const l = look(n); return `${l.attr}${fg(l.color)}${l.icon} ${n.name}${n.type === 'dir' ? '/' : ''}${RESET}`; };
const err = (ctx: CmdCtx, msg: string): number => { ctx.print(c(palette.red, msg)); return 1; };
const human = (n: number): string => (n < 1024 ? `${n}B` : n < 1048576 ? `${(n / 1024).toFixed(1)}K` : `${(n / 1048576).toFixed(1)}M`);
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
function when(ms: number): string {
  const d = new Date(ms);
  return `${MONTHS[d.getUTCMonth()]} ${String(d.getUTCDate()).padStart(2)} ${String(d.getUTCHours()).padStart(2, '0')}:${String(d.getUTCMinutes()).padStart(2, '0')}`;
}
const winKind = (ctx: CmdCtx): boolean => ctx.kind === 'pwsh' || ctx.kind === 'powershell' || ctx.kind === 'cmd';
const winPath = (p: string): string => 'C:' + fakeFs.display(p, '\\').replace(/^~/, '\\Users\\kekenik');

function columns(ctx: CmdCtx, items: FsNode[]): void {
  const labels = items.map(label);
  const width = Math.max(...labels.map((l) => strWidth(l))) + 2;
  const perRow = Math.max(1, Math.floor((ctx.cols - 1) / width));
  const rows = Math.ceil(items.length / perRow);
  for (let r = 0; r < rows; r++) {
    let line = '';
    for (let col = 0; col < perRow; col++) {
      const i = col * rows + r;
      if (i < items.length) line += padEndW(labels[i], width);
    }
    ctx.print(line.trimEnd());
  }
}

function longList(ctx: CmdCtx, items: FsNode[]): void {
  ctx.print(dim(`total ${items.length * 4}`));
  for (const n of items) {
    const perms = n.type === 'dir' ? 'drwxr-xr-x' : n.exec ? '-rwxr-xr-x' : '-rw-r--r--';
    ctx.print(`${dim(perms)}  ${c(palette.yellow, 'kekenik')}  ${c(palette.green, padStartW(human(fakeFs.size(n)), 6))}  ${dim(when(n.mtime))}  ${label(n)}`);
  }
}

export const coreCommands: Record<string, CommandDef> = {
  ls: {
    desc: 'List directory contents (-l long, -a all)', group: 'Files',
    run(ctx) {
      const flags = ctx.args.filter((a) => /^-\w+$/.test(a)).join('');
      const targets = ctx.args.filter((a) => !/^-\w+$/.test(a));
      if (!targets.length) targets.push('.');
      let status = 0;
      targets.forEach((t, idx) => {
        const p = fakeFs.resolve(ctx.cwd, t);
        const node = fakeFs.get(p);
        if (!node) { status = 2; err(ctx, `ls: cannot access '${t}': No such file or directory`); return; }
        if (targets.length > 1) ctx.print((idx ? '\n' : '') + bold(t + ':'));
        const items = node.type === 'dir' ? (fakeFs.list(p) ?? []).filter((n) => flags.includes('a') || !n.name.startsWith('.')) : [node];
        if (!items.length) return;
        if (flags.includes('l')) longList(ctx, items); else columns(ctx, items);
      });
      return status;
    },
  },
  cd: {
    desc: 'Change directory', group: 'Files', usage: 'cd [path|-]',
    run(ctx) {
      const arg = ctx.args[0];
      const target = !arg ? HOME : arg === '-' ? ctx.shell.prevCwd : fakeFs.resolve(ctx.cwd, arg);
      const node = fakeFs.get(target);
      if (!node) return err(ctx, `cd: no such file or directory: ${arg}`);
      if (node.type !== 'dir') return err(ctx, `cd: not a directory: ${arg}`);
      ctx.setCwd(target);
    },
  },
  pwd: { desc: 'Print working directory', group: 'Files', run: (ctx) => ctx.print(winKind(ctx) ? winPath(ctx.cwd) : ctx.cwd) },
  cat: {
    desc: 'Print file contents (try: cat bigfile.log · cat /dev/urandom)', group: 'Files',
    async run(ctx) {
      if (!ctx.args.length) return err(ctx, 'cat: missing file operand');
      let status = 0;
      for (const a of ctx.args) {
        const abs = fakeFs.resolve(ctx.cwd, a);
        if (abs === '/dev/urandom') { await streamGarbage(ctx); continue; }
        if (abs.endsWith('/bigfile.log')) { await streamBigLog(ctx); continue; }
        const n = fakeFs.get(abs);
        if (!n) status = err(ctx, `cat: ${a}: No such file or directory`);
        else if (n.type === 'dir') status = err(ctx, `cat: ${a}: Is a directory`);
        else ctx.print(n.content.replace(/\n$/, ''));
      }
      return status;
    },
  },
  echo: { desc: 'Print arguments', group: 'System', run: (ctx) => ctx.print(ctx.args.join(' ')) },
  clear: { desc: 'Clear the screen (Ctrl+L)', group: 'System', run: (ctx) => ctx.shell.clear() },
  mkdir: {
    desc: 'Create directories', group: 'Files',
    run(ctx) {
      let status = 0;
      for (const a of ctx.args.filter((x) => !x.startsWith('-'))) {
        const e = fakeFs.mkdir(fakeFs.resolve(ctx.cwd, a));
        if (e && !(e === 'File exists' && ctx.args.includes('-p'))) status = err(ctx, `mkdir: cannot create directory '${a}': ${e}`);
      }
      return status;
    },
  },
  touch: {
    desc: 'Create empty files', group: 'Files',
    run(ctx) {
      let status = 0;
      for (const a of ctx.args) { const e = fakeFs.touch(fakeFs.resolve(ctx.cwd, a)); if (e) status = err(ctx, `touch: cannot touch '${a}': ${e}`); }
      return status;
    },
  },
  rm: {
    desc: 'Remove files (-r for directories)', group: 'Files',
    run(ctx) {
      const flags = ctx.args.filter((a) => /^-\w+$/.test(a)).join('');
      let status = 0;
      for (const a of ctx.args.filter((x) => !/^-\w+$/.test(x))) {
        const e = fakeFs.remove(fakeFs.resolve(ctx.cwd, a), flags.includes('r') || flags.includes('R'));
        if (e && !flags.includes('f')) status = err(ctx, `rm: cannot remove '${a}': ${e}`);
      }
      return status;
    },
  },
  whoami: { desc: 'Print the current user', group: 'System', run: (ctx) => ctx.print(winKind(ctx) ? 'kekenik-pc\\kekenik' : 'kekenik') },
  date: { desc: 'Print the date and time', group: 'System', run: (ctx) => { const d = new Date(); ctx.print(`${d.toDateString()} ${d.toTimeString().slice(0, 17)}`); } },
  history: {
    desc: 'Show command history', group: 'System',
    run(ctx) { ctx.shell.history.forEach((h, i) => ctx.print(`${dim(padStartW(String(i + 1), 5))}  ${h}`)); },
  },
  env: {
    desc: 'Print environment variables', group: 'System',
    run(ctx) { for (const [k, v] of Object.entries({ ...ctx.shell.env, PWD: ctx.cwd }).sort()) ctx.print(`${c(palette.cyan, k)}${dim('=')}${v}`); },
  },
  exit: { desc: 'Close the shell session', group: 'System', run: (ctx) => ctx.shell.exit(0) },
  theme: {
    desc: 'Show the active colour theme', group: 'Showcase',
    run(ctx) {
      const t = defaultTheme.terminal;
      ctx.print();
      ctx.print(`  ${c(palette.pink, 'Theme', BOLD)}  ${bold(defaultTheme.name)} ${dim('· dark · aurora accent')}`);
      ctx.print();
      const row = (list: string[]) => '  ' + list.map((col) => `${bg(col)}    ${RESET}`).join('');
      ctx.print(row(t.ansi.slice(0, 8)));
      ctx.print(row(t.ansi.slice(8)));
      ctx.print();
      ctx.print(`  ${dim('background')} ${bg(t.background)}  ${RESET} ${t.background}   ${dim('foreground')} ${bg(t.foreground)}  ${RESET} ${t.foreground}   ${dim('cursor')} ${bg(t.cursor)}  ${RESET} ${t.cursor}`);
      ctx.print();
    },
  },
};
