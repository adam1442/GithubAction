import { BOLD, RESET, bg, c, fg, palette, strWidth } from './ansi';
import { fakeFs } from './fakeFs';
import { gitSummary } from './fakeGit';
import type { ProfileKind } from './shellTypes';

export interface PromptInput {
  kind: ProfileKind;
  cwd: string;
  user: string;
  host: string;
  status: number;
  durationMs: number;
  leadingBlank: boolean;
}
export interface BuiltPrompt { text: string; width: number }

interface Seg { text: string; fg: string; bg: string; bold?: boolean }

const G = { folder: '\uf07c', branch: '\ue0a0', user: '\uf007', clock: '\uf017', arrow: '\ue0b0', capL: '\ue0b6', ubuntu: '\uf31b' };

function chain(segs: Seg[]): string {
  if (!segs.length) return '';
  let s = fg(segs[0].bg) + G.capL;
  segs.forEach((seg, i) => {
    s += bg(seg.bg) + fg(seg.fg) + (seg.bold ? BOLD : '') + seg.text + (seg.bold ? '\x1b[22m' : '');
    const next = segs[i + 1];
    s += next ? bg(next.bg) + fg(seg.bg) + G.arrow : RESET + fg(seg.bg) + G.arrow;
  });
  return s + RESET;
}

export function formatDuration(ms: number): string {
  if (ms < 10_000) return `${(ms / 1000).toFixed(1)}s`;
  const s = Math.round(ms / 1000);
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m ${s % 60}s`;
}

function shorten(path: string, sep: '/' | '\\'): string {
  const parts = path.split(sep);
  return parts.length > 4 ? ['…', ...parts.slice(-3)].join(sep) : path;
}

function gitText(cwd: string): { text: string; dirty: boolean } | null {
  const g = gitSummary(cwd);
  if (!g) return null;
  const marks = [g.ahead ? `⇡${g.ahead}` : '', g.behind ? `⇣${g.behind}` : '', g.staged ? `+${g.staged}` : '', g.conflicted ? `✖${g.conflicted}` : '', g.modified ? `!${g.modified}` : '', g.untracked ? `?${g.untracked}` : ''].filter(Boolean);
  const dirty = !!(g.staged || g.modified || g.untracked || g.conflicted);
  return { text: ` ${G.branch} ${g.detached ? '@' : ''}${g.branch}${marks.length ? ' ' + marks.join(' ') : ' ✔'} `, dirty };
}

function fancy(i: PromptInput, cols: number): BuiltPrompt {
  const win = i.kind === 'pwsh';
  const path = shorten(fakeFs.display(i.cwd, win ? '\\' : '/'), win ? '\\' : '/');
  const git = gitText(i.cwd);
  const optional: Seg[] = [];
  if (i.status !== 0) optional.push({ text: ` ✘ ${i.status} `, fg: palette.ink, bg: palette.red, bold: true });
  if (i.durationMs > 1000) optional.push({ text: ` ${G.clock} ${formatDuration(i.durationMs)} `, fg: palette.text, bg: palette.faint });
  const head: Seg = win
    ? { text: ' PS ', fg: palette.ink, bg: palette.blue, bold: true }
    : { text: ` ${G.ubuntu} `, fg: palette.ink, bg: palette.orange };
  const userSeg: Seg = { text: ` ${G.user} ${i.user} `, fg: '#ffffff', bg: palette.violet, bold: true };
  const pathSeg: Seg = { text: ` ${G.folder} ${path} `, fg: palette.cyan, bg: palette.panel2 };
  const gitSeg: Seg[] = git ? [{ text: git.text, fg: palette.ink, bg: git.dirty ? palette.yellow : palette.green, bold: true }] : [];
  let segs = [head, userSeg, pathSeg, ...gitSeg, ...optional];
  const width = (s: Seg[]) => s.reduce((n, x) => n + strWidth(x.text) + 1, 1);
  if (width(segs) > cols - 2) segs = [head, pathSeg, ...gitSeg, ...optional];
  if (width(segs) > cols - 2) segs = [pathSeg, ...gitSeg];
  const ok = i.status === 0;
  const line2 = `${BOLD}${fg(ok ? palette.green : palette.red)}❯${RESET} `;
  return { text: (i.leadingBlank ? '\r\n' : '') + chain(segs) + '\r\n' + line2, width: 2 };
}

export function buildPrompt(i: PromptInput, cols: number): BuiltPrompt {
  const blank = i.leadingBlank ? '\r\n' : '';
  switch (i.kind) {
    case 'powershell': {
      const text = `${BOLD}${fg('#ffffff')}PS${RESET} ${c(palette.yellow, 'C:' + fakeFs.display(i.cwd, '\\').replace(/^~/, '\\Users\\' + i.user))}${c(palette.dim, '>')} `;
      return { text: blank + text, width: strWidth(text) };
    }
    case 'cmd': {
      const text = `${fg(palette.text)}C:${fakeFs.display(i.cwd, '\\').replace(/^~/, '\\Users\\' + i.user)}>${RESET}`;
      return { text: blank + text, width: strWidth(text) };
    }
    case 'gitbash': {
      const git = gitSummary(i.cwd);
      const line1 = `${c(palette.magenta, `${i.user}@PC`)} ${c(palette.violet, 'MINGW64')} ${c(palette.yellow, fakeFs.display(i.cwd))}${git ? ' ' + c(palette.cyan, `(${git.branch})`) : ''}`;
      return { text: blank + line1 + '\r\n$ ', width: 2 };
    }
    default:
      return fancy(i, cols);
  }
}
