import { fakeFs } from './fakeFs';
import type { ProfileDef, PtyHandle } from '../types';
import { FakeShell } from './fakeShell';
import { fromWinPath } from './winPath';

/** Backend contract: the producer pauses when un-acked output exceeds this. */
export const FLOW_LIMIT = 128 * 1024;
let counter = 0;

export class MockPty implements PtyHandle {
  readonly id = `mock-${++counter}`;
  private dataCbs = new Set<(d: Uint8Array) => void>();
  private exitCbs = new Set<(c: number | null) => void>();
  private readonly shell: FakeShell;
  private readonly enc = new TextEncoder();
  private readonly dec = new TextDecoder();
  private pending = '';
  private scheduled = false;
  private unacked = 0;
  private waiters: (() => void)[] = [];
  private exited = false;

  constructor(profile: ProfileDef, cols: number, rows: number, cwd?: string) {
    this.shell = new FakeShell({ write: (s) => this.emit(s), exit: (code) => this.finish(code), drain: () => this.drain() }, profile.kind, cols, rows);
    // like the real backend: an unknown directory falls back to its nearest existing ancestor
    let dir = cwd ? fromWinPath(cwd) : '';
    while (dir.length > 1 && !fakeFs.list(dir)) dir = dir.slice(0, dir.lastIndexOf('/')) || '/';
    if (dir && fakeFs.list(dir)) this.shell.cwd = dir;
    setTimeout(() => this.shell.start(), 0); // one-shot: lets the caller subscribe first
  }

  private emit(s: string): void {
    if (this.exited) return;
    this.pending += s;
    if (!this.scheduled) { this.scheduled = true; queueMicrotask(() => this.flush()); }
  }

  private flush(): void {
    this.scheduled = false;
    if (!this.pending) return;
    const bytes = this.enc.encode(this.pending);
    this.pending = '';
    this.unacked += bytes.length;
    this.dataCbs.forEach((cb) => cb(bytes));
  }

  private drain(): Promise<void> {
    return this.unacked <= FLOW_LIMIT ? Promise.resolve() : new Promise((res) => this.waiters.push(res));
  }

  private finish(code: number | null): void {
    if (this.exited) return;
    this.flush();
    this.exited = true;
    this.shell.dispose();
    this.waiters.splice(0).forEach((w) => w());
    this.exitCbs.forEach((cb) => cb(code));
  }

  onData(cb: (d: Uint8Array) => void): () => void { this.dataCbs.add(cb); return () => this.dataCbs.delete(cb); }
  onExit(cb: (c: number | null) => void): () => void { this.exitCbs.add(cb); return () => this.exitCbs.delete(cb); }
  write(data: string | Uint8Array): void { if (!this.exited) this.shell.input(typeof data === 'string' ? data : this.dec.decode(data, { stream: true })); }
  resize(cols: number, rows: number): void { this.shell.resize(cols, rows); }
  ack(bytes: number): void {
    this.unacked = Math.max(0, this.unacked - bytes);
    if (this.unacked <= FLOW_LIMIT) this.waiters.splice(0).forEach((w) => w());
  }
  async kill(): Promise<void> { this.finish(null); }
  async getCwd(): Promise<string | null> { return this.shell.getCwd(); }
}
