/** Interactive fake shell: real line editor, history, completion and ANSI echo — no timers while idle. */
import { cellWidth, c, dim, palette } from './ansi';
import { bannerText } from './commands/demos';
import { aliases, commandNames, registry } from './commands';
import { toMsysPath, toWinPath } from './winPath';
import { fakeFs, HOME } from './fakeFs';
import { buildPrompt } from './prompt';
import type { CmdCtx, InputToken, ProfileKind, ShellHost } from './shellTypes';

const PASTE_END = '\x1b[201~';
const FINAL_KEYS: Record<string, string> = { A: 'up', B: 'down', C: 'right', D: 'left', H: 'home', F: 'end' };
const TILDE_KEYS: Record<number, string> = { 1: 'home', 7: 'home', 4: 'end', 8: 'end', 3: 'delete', 5: 'pageup', 6: 'pagedown', 2: 'insert' };

export interface ParseState { paste: string | null }

/** Decode a chunk of terminal input into keys, characters, pastes and SGR mouse events. */
export function parseInput(s: string, st: ParseState): InputToken[] {
  const out: InputToken[] = [];
  let i = 0;
  while (i < s.length) {
    if (st.paste !== null) {
      const end = s.indexOf(PASTE_END, i);
      if (end < 0) { st.paste += s.slice(i); return out; }
      out.push({ t: 'paste', text: st.paste + s.slice(i, end) });
      st.paste = null;
      i = end + PASTE_END.length;
      continue;
    }
    const ch = s[i];
    if (ch === '\x1b') {
      const n = s[i + 1];
      if (n === '[') {
        let j = i + 2;
        while (j < s.length && s[j] >= '0' && s[j] <= '?') j++;
        const params = s.slice(i + 2, j);
        while (j < s.length && s[j] >= ' ' && s[j] <= '/') j++;
        const final = s[j];
        i = j + 1;
        if (final === undefined) break;
        const nums = params.replace(/^[<?]/, '').split(';').map((x) => parseInt(x, 10) || 0);
        if (params.startsWith('<') && (final === 'M' || final === 'm')) {
          out.push({ t: 'mouse', btn: nums[0], x: nums[1], y: nums[2], press: final === 'M' });
          continue;
        }
        if (final === '~' && nums[0] === 200) { st.paste = ''; continue; }
        const mod = nums.length > 1 ? nums[1] - 1 : 0;
        const flags = { shift: !!(mod & 1), alt: !!(mod & 2), ctrl: !!(mod & 4) };
        const key = final === '~' ? TILDE_KEYS[nums[0]] : final === 'Z' ? 'tab' : FINAL_KEYS[final];
        if (key) out.push({ t: 'key', key, ...flags, shift: flags.shift || final === 'Z' });
        continue;
      }
      if (n === 'O' && s[i + 2]) {
        const key = FINAL_KEYS[s[i + 2]];
        if (key) out.push({ t: 'key', key });
        i += 3;
        continue;
      }
      if (n === undefined) { out.push({ t: 'key', key: 'escape' }); i++; continue; }
      out.push({ t: 'key', key: n.toLowerCase(), alt: true });
      i += 2;
      continue;
    }
    const cp = s.codePointAt(i)!;
    const len = cp > 0xffff ? 2 : 1;
    i += len;
    if (cp === 13 || cp === 10) out.push({ t: 'key', key: 'enter' });
    else if (cp === 127 || cp === 8) out.push({ t: 'key', key: 'backspace' });
    else if (cp === 9) out.push({ t: 'key', key: 'tab' });
    else if (cp < 32) out.push({ t: 'key', key: String.fromCharCode(cp + 96), ctrl: true });
    else out.push({ t: 'char', ch: String.fromCodePoint(cp) });
  }
  return out;
}

interface Segment { words: string[]; opAfter: string }

/** Split a command line into words (quotes, ~ and $VAR expansion) separated by ; && || */
export function parseLine(text: string, env: Record<string, string>): Segment[] {
  const segs: Segment[] = [];
  let words: string[] = [];
  let cur = '';
  let has = false;
  let quote: '"' | "'" | null = null;
  const expand = (w: string) => w.replace(/\$(\w+)/g, (_, k: string) => env[k] ?? '');
  const push = () => { if (has) words.push(cur); cur = ''; has = false; };
  const end = (op: string) => { push(); segs.push({ words, opAfter: op }); words = []; };
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quote) {
      if (ch === quote) quote = null;
      else cur += quote === '"' ? expand(ch === '$' ? text.slice(i).match(/^\$\w+/)?.[0] ?? ch : ch) : ch;
      if (quote === '"' && ch === '$') { const m = text.slice(i).match(/^\$\w+/); if (m) i += m[0].length - 1; }
      continue;
    }
    if (ch === '"' || ch === "'") { quote = ch; has = true; continue; }
    if (ch === ' ' || ch === '\t') { push(); continue; }
    if (ch === ';') { end(';'); continue; }
    if ((ch === '&' || ch === '|') && text[i + 1] === ch) { end(ch + ch); i++; continue; }
    if (ch === '$') { const m = text.slice(i).match(/^\$\w+/); if (m) { cur += env[m[0].slice(1)] ?? ''; has = true; i += m[0].length - 1; continue; } }
    if (ch === '~' && !has && (text[i + 1] === undefined || text[i + 1] === '/' || text[i + 1] === ' ')) { cur += HOME; has = true; continue; }
    cur += ch;
    has = true;
  }
  end('');
  return segs.filter((s) => s.words.length);
}

/** A real shell would also cap what one paste can do to the line editor. */
const MAX_LINE = 32768;
let bannerShown = false;
const sharedHistory: string[] = [];

const isMark = (ch: string): boolean => {
  const cp = ch.codePointAt(0) ?? 0;
  return (cp >= 0x300 && cp <= 0x36f) || (cp >= 0x64b && cp <= 0x65f) || cp === 0x670 || (cp >= 0x6d6 && cp <= 0x6dc) || (cp >= 0xfe00 && cp <= 0xfe0f);
};

export class FakeShell {
  cwd = HOME;
  prevCwd = HOME;
  readonly user = 'kekenik';
  readonly host = 'KEKENIK-PC';
  private line: string[] = [];
  private cur = 0;
  private histIdx = 0;
  private draft = '';
  private promptWidth = 2;
  private curRow = 0;
  private lastStatus = 0;
  private lastDuration = 0;
  /** Exit code of the command that just finished; emitted once as OSC 133;D with the next prompt. */
  private cmdDone: number | null = null;
  private lastTab = false;
  private running: AbortController | null = null;
  private capture: ((t: InputToken) => void) | null = null;
  private resizeHandlers = new Set<(c: number, r: number) => void>();
  private disposed = false;
  private parseState: ParseState = { paste: null };

  constructor(private host_: ShellHost, private kind: ProfileKind, public cols: number, public rows: number) {}

  private get env(): Record<string, string> {
    return { HOME, USER: this.user, PWD: this.cwd, SHELL: this.kind === 'gitbash' ? '/usr/bin/bash' : this.kind === 'wsl' ? '/bin/bash' : 'pwsh', TERM: 'xterm-256color', COLORTERM: 'truecolor', LANG: 'en_US.UTF-8', TERM_PROGRAM: 'Kekenik', TERM_PROGRAM_VERSION: '0.1.0', PATH: '/usr/local/bin:/usr/bin:/bin:/mnt/c/Windows/System32' };
  }

  start(): void {
    this.write('\x1b[?2004h');
    if (!bannerShown) { bannerShown = true; this.write(bannerText(this.cols)); }
    this.showPrompt();
  }

  dispose(): void {
    this.disposed = true;
    this.running?.abort();
  }

  resize(cols: number, rows: number): void {
    this.cols = cols;
    this.rows = rows;
    if (!this.running) this.curRow = Math.floor((this.promptWidth + this.cellsTo(this.cur)) / cols);
    this.resizeHandlers.forEach((h) => h(cols, rows));
  }

  getCwd(): string { return this.cwd; }

  input(data: string): void {
    for (const t of parseInput(data, this.parseState)) {
      if (this.disposed) return;
      this.handle(t);
    }
  }

  private write(s: string): void { if (!this.disposed) this.host_.write(s); }

  // ---------- prompt & rendering ----------
  private showPrompt(opts: { clear?: boolean; keepLine?: boolean } = {}): void {
    const p = buildPrompt({ kind: this.kind, cwd: this.cwd, user: this.user, host: this.host, status: this.lastStatus, durationMs: this.lastDuration, leadingBlank: !opts.clear }, this.cols);
    const done = this.cmdDone === null ? '' : `\x1b]133;D;${this.cmdDone}\x07`;
    this.cmdDone = null;
    // the same sequences the real integration scripts emit: 9;9 (Windows path) for PowerShell / cmd / Git Bash (+ OSC 7 MSYS path), OSC 7 with the distro as host for WSL
    const cwdSeq = this.kind === 'wsl'
      ? `\x1b]7;file://Ubuntu${encodeURI(this.cwd)}\x1b\\`
      : `${this.kind === 'gitbash' ? `\x1b]7;file://${this.host}${encodeURI(toMsysPath(this.cwd))}\x1b\\` : ''}\x1b]9;9;"${toWinPath(this.cwd)}"\x1b\\`;
    this.write(`${done}${cwdSeq}\x1b]0;${fakeFs.display(this.cwd)}\x07\x1b]133;A\x07${p.text}\x1b]133;B\x07`);
    this.promptWidth = p.width;
    this.curRow = 0;
    if (opts.keepLine) this.redraw();
    else { this.line = []; this.cur = 0; this.histIdx = sharedHistory.length; }
  }

  private cellsTo(n: number): number {
    let w = 0;
    for (let i = 0; i < n; i++) w += cellWidth(this.line[i].codePointAt(0)!);
    return w;
  }

  private redraw(): void {
    const pw = this.promptWidth;
    let out = this.curRow > 0 ? `\x1b[${this.curRow}A\r` : '\r';
    out += `\x1b[${pw}C` + this.line.join('');
    const total = pw + this.cellsTo(this.line.length);
    if (this.line.length && total % this.cols === 0) out += ' \r';
    out += '\x1b[J';
    const endRow = Math.floor(total / this.cols);
    const cells = pw + this.cellsTo(this.cur);
    const row = Math.floor(cells / this.cols);
    if (endRow > row) out += `\x1b[${endRow - row}A`;
    out += `\x1b[${(cells % this.cols) + 1}G`;
    this.curRow = row;
    this.write(out);
  }

  private placeCursor(): void {
    const cells = this.promptWidth + this.cellsTo(this.cur);
    const row = Math.floor(cells / this.cols);
    let out = '';
    if (row < this.curRow) out += `\x1b[${this.curRow - row}A`;
    else if (row > this.curRow) out += `\x1b[${row - this.curRow}B`;
    out += `\x1b[${(cells % this.cols) + 1}G`;
    this.curRow = row;
    this.write(out);
  }

  private moveToEnd(): void { this.cur = this.line.length; this.placeCursor(); }

  private insert(text: string): void {
    const chars = Array.from(text).filter((ch) => { const cp = ch.codePointAt(0)!; return cp >= 32 && cp !== 127; });
    if (!chars.length) return;
    const atEnd = this.cur === this.line.length;
    const room = MAX_LINE - this.line.length;
    if (room <= 0) return;
    const take = chars.length > room ? chars.slice(0, room) : chars;
    this.line = this.line.slice(0, this.cur).concat(take, this.line.slice(this.cur)); // no spread: a 1 MB paste must not overflow the call stack
    this.cur += take.length;
    if (atEnd && chars.length === 1) {
      const total = this.promptWidth + this.cellsTo(this.line.length);
      this.write(chars[0] + (total % this.cols === 0 ? ' \r' : ''));
      this.curRow = Math.floor(total / this.cols);
    } else this.redraw();
  }

  private setLine(text: string): void {
    this.line = Array.from(text);
    this.cur = this.line.length;
    this.redraw();
  }

  /** Backspace removes a whole grapheme: a base letter with its combining marks (harakat…); ZWNJ / ZWJ are ordinary single characters. */
  private deleteBack(): void {
    let from = this.cur - 1;
    while (from > 0 && isMark(this.line[from])) from--;
    this.line.splice(from, this.cur - from);
    this.cur = from;
    this.redraw();
  }

  private wordStart(from: number): number {
    let i = from;
    while (i > 0 && this.line[i - 1] === ' ') i--;
    while (i > 0 && this.line[i - 1] !== ' ') i--;
    return i;
  }

  private wordEnd(from: number): number {
    let i = from;
    while (i < this.line.length && this.line[i] === ' ') i++;
    while (i < this.line.length && this.line[i] !== ' ') i++;
    return i;
  }

  // ---------- input handling ----------
  private handle(t: InputToken): void {
    if (this.capture) { this.capture(t); return; }
    if (this.running) {
      if (t.t === 'key' && t.ctrl && t.key === 'c') {
        this.write('^C\r\n');
        this.running.abort();
      }
      return;
    }
    if (t.t === 'mouse') return;
    if (t.t === 'paste') { this.lastTab = false; this.insert(t.text.replace(/\r?\n/g, ' ')); return; }
    if (t.t === 'char') { this.lastTab = false; this.insert(t.ch); return; }
    if (t.key !== 'tab') this.lastTab = false;
    if (t.ctrl) { this.ctrlKey(t.key); return; }
    switch (t.key) {
      case 'enter': this.submit(); break;
      case 'backspace': if (this.cur > 0) this.deleteBack(); break;
      case 'delete': if (this.cur < this.line.length) { this.line.splice(this.cur, 1); this.redraw(); } break;
      case 'left': if (this.cur > 0) { this.cur--; while (this.cur > 0 && isMark(this.line[this.cur])) this.cur--; this.placeCursor(); } break;
      case 'right': if (this.cur < this.line.length) { this.cur++; while (this.cur < this.line.length && isMark(this.line[this.cur])) this.cur++; this.placeCursor(); } break;
      case 'home': this.cur = 0; this.placeCursor(); break;
      case 'end': this.moveToEnd(); break;
      case 'up': this.history(-1); break;
      case 'down': this.history(1); break;
      case 'tab': if (!t.shift) this.complete(); break;
      case 'b': if (t.alt) { this.cur = this.wordStart(this.cur); this.placeCursor(); } break;
      case 'f': if (t.alt) { this.cur = this.wordEnd(this.cur); this.placeCursor(); } break;
    }
  }

  private ctrlKey(key: string): void {
    switch (key) {
      case 'a': case 'home': this.cur = 0; this.placeCursor(); break;
      case 'e': case 'end': this.moveToEnd(); break;
      case 'u': this.line.splice(0, this.cur); this.cur = 0; this.redraw(); break;
      case 'k': this.line.splice(this.cur); this.redraw(); break;
      case 'w': { const s = this.wordStart(this.cur); this.line.splice(s, this.cur - s); this.cur = s; this.redraw(); break; }
      case 'left': this.cur = this.wordStart(this.cur); this.placeCursor(); break;
      case 'right': this.cur = this.wordEnd(this.cur); this.placeCursor(); break;
      case 'l': this.write('\x1b[2J\x1b[3J\x1b[H'); this.showPrompt({ clear: true, keepLine: true }); break;
      case 'c': this.moveToEnd(); this.write('^C\r\n'); this.lastStatus = 130; this.lastDuration = 0; this.showPrompt(); break;
      case 'd':
        if (!this.line.length) { this.write('exit\r\n'); this.host_.exit(0); this.disposed = true; }
        else if (this.cur < this.line.length) { this.line.splice(this.cur, 1); this.redraw(); }
        break;
    }
  }

  private history(dir: -1 | 1): void {
    const h = sharedHistory;
    if (dir === -1 && this.histIdx === h.length) this.draft = this.line.join('');
    const next = this.histIdx + dir;
    if (next < 0 || next > h.length) return;
    this.histIdx = next;
    this.setLine(next === h.length ? this.draft : h[next]);
  }

  // ---------- completion ----------
  private complete(): void {
    let start = this.cur;
    while (start > 0 && this.line[start - 1] !== ' ') start--;
    const word = this.line.slice(start, this.cur).join('');
    const first = !this.line.slice(0, start).some((ch) => ch !== ' ');
    let items: { name: string; dir: boolean }[] = [];
    if (first && !/[/\\]/.test(word) && !word.startsWith('.') && !word.startsWith('~')) {
      const names = [...commandNames(), ...Object.keys(aliases)];
      items = [...new Set(names)].filter((n) => n.startsWith(word)).sort().map((name) => ({ name, dir: false }));
    } else {
      const slash = Math.max(word.lastIndexOf('/'), word.lastIndexOf('\\'));
      const dirPart = word.slice(0, slash + 1);
      const base = word.slice(slash + 1);
      const entries = fakeFs.list(fakeFs.resolve(this.cwd, dirPart || '.')) ?? [];
      items = entries
        .filter((e) => e.name.startsWith(base) && (base.startsWith('.') || !e.name.startsWith('.')))
        .map((e) => ({ name: dirPart + e.name + (e.type === 'dir' ? '/' : ''), dir: e.type === 'dir' }));
    }
    if (!items.length) { this.write('\x07'); return; }
    if (items.length === 1) {
      this.insert(items[0].name.slice(word.length) + (items[0].dir ? '' : ' '));
      return;
    }
    let prefix = items[0].name;
    for (const it of items) while (!it.name.startsWith(prefix)) prefix = prefix.slice(0, -1);
    if (prefix.length > word.length) { this.insert(prefix.slice(word.length)); return; }
    if (!this.lastTab) { this.lastTab = true; this.write('\x07'); return; }
    this.moveToEnd();
    const labels = items.map((it) => (it.dir ? c(palette.blue, it.name.replace(/^.*[/\\](?=.)/, ''), '\x1b[1m') : it.name.replace(/^.*[/\\](?=.)/, '')));
    const plain = items.map((it) => it.name.replace(/^.*[/\\](?=.)/, ''));
    const width = Math.max(...plain.map((p) => Array.from(p).length)) + 2;
    const perRow = Math.max(1, Math.floor(this.cols / width));
    const rows = Math.ceil(labels.length / perRow);
    let out = '\r\n';
    for (let r = 0; r < rows; r++) {
      for (let col = 0; col < perRow; col++) {
        const idx = col * rows + r;
        if (idx < labels.length) out += labels[idx] + ' '.repeat(width - Array.from(plain[idx]).length);
      }
      out += '\r\n';
    }
    this.write(out);
    this.showPrompt({ keepLine: true });
  }

  // ---------- execution ----------
  private submit(): void {
    this.moveToEnd();
    this.write('\r\n');
    const text = this.line.join('').trim();
    this.line = [];
    this.cur = 0;
    if (!text) { this.showPrompt(); return; }
    if (sharedHistory[sharedHistory.length - 1] !== text) sharedHistory.push(text);
    this.write('\x1b]133;C\x07');
    void this.execute(text);
  }

  private async execute(text: string): Promise<void> {
    const ctrl = new AbortController();
    this.running = ctrl;
    const t0 = performance.now();
    let status = 0;
    try {
      status = await this.runLine(text, ctrl.signal);
    } catch (e) {
      if (ctrl.signal.aborted) status = 130;
      else { this.write(c(palette.red, `error: ${(e as Error).message}`) + '\r\n'); status = 1; }
    }
    this.running = null;
    this.capture = null;
    if (this.disposed) return;
    this.lastStatus = status;
    this.cmdDone = status;
    this.lastDuration = /^\s*(tui|help|exit)\b/.test(text) ? 0 : performance.now() - t0;
    this.showPrompt();
  }

  private async runLine(text: string, signal: AbortSignal): Promise<number> {
    let status = 0;
    let op = ';';
    for (const seg of parseLine(text, this.env)) {
      const skip = (op === '&&' && status !== 0) || (op === '||' && status === 0);
      if (!skip) status = await this.runSimple(seg.words, text, signal);
      op = seg.opAfter;
    }
    return status;
  }

  private async runSimple(words: string[], raw: string, signal: AbortSignal): Promise<number> {
    const winKind = this.kind === 'pwsh' || this.kind === 'powershell' || this.kind === 'cmd';
    let name = winKind ? words[0].toLowerCase() : words[0];
    let args = words.slice(1);
    const alias = aliases[name];
    if (alias) { name = alias[0]; args = [...alias.slice(1), ...args]; }
    const def = registry[name];
    if (!def) {
      const msg = this.kind === 'pwsh' || this.kind === 'powershell'
        ? `${name}: The term '${name}' is not recognized as a name of a cmdlet, function, script file, or executable program.`
        : this.kind === 'cmd' ? `'${name}' is not recognized as an internal or external command,\r\noperable program or batch file.`
        : `bash: ${name}: command not found`;
      this.write(c(palette.red, msg) + '\r\n' + dim(`  try ${c(palette.cyan, 'help')} to see what this demo shell can do`) + '\r\n');
      return 127;
    }
    const ret = await def.run(this.makeCtx(args, raw, signal));
    return typeof ret === 'number' ? ret : 0;
  }

  private makeCtx(args: string[], raw: string, signal: AbortSignal): CmdCtx {
    const self = this;
    const guard = (s: string) => { if (!signal.aborted) self.write(s); };
    const abortError = () => new DOMException('Aborted', 'AbortError');
    return {
      args, raw, signal, kind: this.kind,
      get cwd() { return self.cwd; },
      get cols() { return self.cols; },
      get rows() { return self.rows; },
      out: guard,
      print: (s = '') => guard(s.replace(/\r?\n/g, '\r\n') + '\r\n'),
      sleep: (ms) => new Promise<void>((resolve, reject) => {
        if (signal.aborted) { reject(abortError()); return; }
        const onAbort = () => { clearTimeout(timer); reject(abortError()); };
        const timer = setTimeout(() => { signal.removeEventListener('abort', onAbort); resolve(); }, ms);
        signal.addEventListener('abort', onAbort, { once: true });
      }),
      drain: () => this.host_.drain(),
      setCwd: (p) => { self.prevCwd = self.cwd; self.cwd = p; },
      capture: (handler) => { self.capture = handler; return () => { if (self.capture === handler) self.capture = null; }; },
      onResize: (h) => { self.resizeHandlers.add(h); return () => self.resizeHandlers.delete(h); },
      shell: {
        history: sharedHistory,
        get prevCwd() { return self.prevCwd; },
        user: this.user, host: this.host, env: this.env,
        exit: (code) => { self.host_.exit(code); self.disposed = true; },
        clear: () => self.write('\x1b[2J\x1b[3J\x1b[H'),
      },
    };
  }
}
