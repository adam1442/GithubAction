import type { ProfileDef } from '../types';

export type ProfileKind = ProfileDef['kind'];

export type InputToken =
  | { t: 'char'; ch: string }
  | { t: 'key'; key: string; ctrl?: boolean; alt?: boolean; shift?: boolean }
  | { t: 'paste'; text: string }
  | { t: 'mouse'; btn: number; x: number; y: number; press: boolean };

export interface ShellHost {
  write(s: string): void;
  exit(code: number): void;
  /** Resolves when un-acked output drops below the flow-control limit. */
  drain(): Promise<void>;
}

export interface CmdCtx {
  args: string[];
  raw: string;
  cwd: string;
  cols: number;
  rows: number;
  kind: ProfileKind;
  signal: AbortSignal;
  /** Raw write (no newline conversion). */
  out(s: string): void;
  /** Write text + newline; `\n` becomes `\r\n`. */
  print(s?: string): void;
  /** Cancellable delay: rejects with AbortError on Ctrl+C. */
  sleep(ms: number): Promise<void>;
  drain(): Promise<void>;
  setCwd(path: string): void;
  /** Route raw input to a handler until released (fullscreen apps). */
  capture(handler: (t: InputToken) => void): () => void;
  onResize(handler: (cols: number, rows: number) => void): () => void;
  shell: {
    history: string[];
    prevCwd: string;
    user: string;
    host: string;
    env: Record<string, string>;
    exit(code: number): void;
    clear(): void;
  };
}

export type CmdFn = (ctx: CmdCtx) => number | void | Promise<number | void>;
export interface CommandDef { run: CmdFn; desc: string; group: 'Files' | 'System' | 'Git' | 'Showcase'; usage?: string }
