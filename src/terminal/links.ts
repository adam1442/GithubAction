import type { IBufferCell, IBufferRange, IDisposable, ILink, ILinkProvider, Terminal } from '@xterm/xterm';

export interface LinkMatch { kind: 'url' | 'file'; text: string; start: number; end: number; path?: string; line?: number; col?: number }

const URL_RE = /\b(?:https?|ftp|file):\/\/[^\s<>"'`\u200c]+/giu;
const PCH = String.raw`[\p{L}\p{M}\p{N}_.@~+\-\u200c]`;
const FILE_RE = new RegExp(
  String.raw`(?:(?<![\p{L}\p{N}_/\\.:~@-])(?:[A-Za-z]:[\\/]|~[\\/]|\.{1,2}[\\/]|[\\/])(?:${PCH}+[\\/])*${PCH}+|(?<![\p{L}\p{N}_/\\.:~@-])(?:${PCH}+[\\/])+${PCH}*\.[A-Za-z0-9]{1,8}\b)(?::\d+(?::\d+)?)?`,
  'gu',
);
const TRAIL = /[.,;:!?'")\]}>]+$/;
const cache = new Map<string, LinkMatch[]>();

/** Pure link finder (URLs, absolute / relative file paths, `path:line:col`). Cached per text. */
export function findLinks(text: string): LinkMatch[] {
  const hit = cache.get(text);
  if (hit) return hit;
  const out: LinkMatch[] = [];
  URL_RE.lastIndex = 0;
  for (let m = URL_RE.exec(text); m; m = URL_RE.exec(text)) {
    const clean = m[0].replace(TRAIL, '');
    if (clean.length > 8) out.push({ kind: 'url', text: clean, start: m.index, end: m.index + clean.length });
  }
  FILE_RE.lastIndex = 0;
  for (let m = FILE_RE.exec(text); m; m = FILE_RE.exec(text)) {
    const clean = m[0].replace(/[.,;]+$/, '');
    const start = m.index;
    const end = start + clean.length;
    if (out.some((u) => start < u.end && end > u.start)) continue;
    const parts = /^(.*?)(?::(\d+)(?::(\d+))?)?$/.exec(clean);
    if (!parts || !parts[1]) continue;
    out.push({ kind: 'file', text: clean, start, end, path: parts[1], line: parts[2] ? Number(parts[2]) : undefined, col: parts[3] ? Number(parts[3]) : undefined });
  }
  out.sort((a, b) => a.start - b.start);
  if (cache.size > 200) cache.clear();
  cache.set(text, out);
  return out;
}

interface Logical { text: string; rows: number[]; cols: number[]; widths: number[] }

/** The wrapped logical line containing buffer row `abs`, with a UTF-16 index → (row, column) map. */
function logicalLine(term: Terminal, abs: number, cell: IBufferCell): Logical | null {
  const buf = term.buffer.active;
  let first = abs;
  while (first > 0 && buf.getLine(first)?.isWrapped) first--;
  let last = abs;
  while (buf.getLine(last + 1)?.isWrapped) last++;
  if (last - first > 12) return null;
  const out: Logical = { text: '', rows: [], cols: [], widths: [] };
  for (let r = first; r <= last; r++) {
    const line = buf.getLine(r);
    if (!line) return null;
    for (let x = 0; x < term.cols; x++) {
      const c = line.getCell(x, cell);
      if (!c) break;
      const w = c.getWidth();
      if (w === 0) continue;
      const chars = c.getChars() || ' ';
      for (let i = 0; i < chars.length; i++) { out.rows.push(r); out.cols.push(x); out.widths.push(w); }
      out.text += chars;
    }
  }
  return out;
}

export interface LinkHost {
  activation(): 'ctrl-click' | 'click';
  openUrl(url: string): void;
  openFile(m: LinkMatch): void;
  hover(m: LinkMatch, ev: MouseEvent): void;
  leave(): void;
}

export function registerLinkProvider(term: Terminal, host: LinkHost): IDisposable {
  const cell = term.buffer.active.getNullCell();
  const provider: ILinkProvider = {
    provideLinks(y, callback) {
      const abs = y - 1;
      const lg = logicalLine(term, abs, cell);
      if (!lg) { callback(undefined); return; }
      const links: ILink[] = [];
      for (const m of findLinks(lg.text)) {
        const lastIdx = m.end - 1;
        if (lg.rows[m.start] > abs || lg.rows[lastIdx] < abs) continue;
        const range: IBufferRange = {
          start: { x: lg.cols[m.start] + 1, y: lg.rows[m.start] + 1 },
          end: { x: lg.cols[lastIdx] + lg.widths[lastIdx], y: lg.rows[lastIdx] + 1 },
        };
        links.push({
          range,
          text: m.text,
          decorations: { pointerCursor: true, underline: true },
          activate(ev) {
            if (host.activation() === 'ctrl-click' && !(ev.ctrlKey || ev.metaKey)) return;
            if (m.kind === 'url') host.openUrl(m.text); else host.openFile(m);
          },
          hover: (ev) => host.hover(m, ev),
          leave: () => host.leave(),
        });
      }
      callback(links.length ? links : undefined);
    },
  };
  return term.registerLinkProvider(provider);
}

/** Link under a client-space point (for the context menu's "Open link"). */
export function linkAtPoint(term: Terminal, clientX: number, clientY: number): LinkMatch | null {
  const screen = term.element?.querySelector('.xterm-screen');
  if (!screen) return null;
  const rect = screen.getBoundingClientRect();
  const col = Math.floor(((clientX - rect.left) / rect.width) * term.cols);
  const row = Math.floor(((clientY - rect.top) / rect.height) * term.rows);
  if (col < 0 || row < 0 || col >= term.cols || row >= term.rows) return null;
  const abs = term.buffer.active.viewportY + row;
  const lg = logicalLine(term, abs, term.buffer.active.getNullCell());
  if (!lg) return null;
  for (const m of findLinks(lg.text)) {
    for (let i = m.start; i < m.end; i++) {
      if (lg.rows[i] === abs && col >= lg.cols[i] && col < lg.cols[i] + lg.widths[i]) return m;
    }
  }
  return null;
}
