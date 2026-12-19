import { Channel, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { readText as readClipboard, writeText as writeClipboard } from '@tauri-apps/plugin-clipboard-manager';
import { openUrl } from '@tauri-apps/plugin-opener';
import type {
  Backend, GitBranchInfo, GitLogEntry, GitStatus,
  ProfileDef, PtyHandle, SpawnOptions,
} from './types';

function asError(error: unknown): Error {
  if (error instanceof Error) return error;
  if (typeof error === 'string') return new Error(error);
  try { return new Error(JSON.stringify(error)); } catch { return new Error(String(error)); }
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try { return await invoke<T>(command, args); } catch (error) { throw asError(error); }
}

/** A raw-channel PTY handle. Data is buffered until TerminalView subscribes. */
class TauriPtyHandle implements PtyHandle {
  id = '';
  readonly dataChannel: Channel<ArrayBuffer>;
  readonly exitChannel: Channel<number | null>;
  private dataListener: ((data: Uint8Array) => void) | null = null;
  private exitListener: ((code: number | null) => void) | null = null;
  private pendingData: Uint8Array[] = [];
  private pendingExit = false;
  private exitValue: number | null = null;
  private exited = false;
  private writeChain: Promise<void> = Promise.resolve();

  constructor() {
    this.dataChannel = new Channel<ArrayBuffer>((data) => this.receiveData(data));
    this.exitChannel = new Channel<number | null>((code) => this.receiveExit(code));
  }

  private receiveData(data: ArrayBuffer): void {
    const bytes = new Uint8Array(data);
    if (!this.dataListener) { this.pendingData.push(bytes); return; }
    this.dataListener(bytes);
  }

  private receiveExit(code: number | null): void {
    if (this.exited) return;
    this.exited = true;
    if (!this.exitListener) { this.pendingExit = true; this.exitValue = code; return; }
    this.exitListener(code);
  }

  onData(cb: (data: Uint8Array) => void): () => void {
    this.dataListener = cb;
    const pending = this.pendingData.splice(0);
    for (const bytes of pending) cb(bytes);
    return () => { if (this.dataListener === cb) this.dataListener = null; };
  }

  onExit(cb: (code: number | null) => void): () => void {
    this.exitListener = cb;
    if (this.pendingExit) { this.pendingExit = false; cb(this.exitValue); }
    return () => { if (this.exitListener === cb) this.exitListener = null; };
  }

  write(data: string | Uint8Array): void {
    if (this.exited) return;
    const bytes = typeof data === 'string' ? new TextEncoder().encode(data) : data;
    // A fresh Uint8Array makes the IPC body a raw ArrayBuffer, never base64/JSON.
    const body = new Uint8Array(bytes);
    this.writeChain = this.writeChain.then(() => invoke<void>('pty_write', body, {
      headers: { 'x-kekenik-pty-id': this.id },
    })).catch(() => undefined); // fire-and-forget; spawn/kill report actionable errors
  }

  resize(cols: number, rows: number): void {
    if (this.exited) return;
    void call('pty_resize', { id: this.id, cols, rows }).catch(() => undefined);
  }

  ack(bytes: number): void {
    if (bytes <= 0 || this.exited) return;
    void call('pty_ack', { id: this.id, n: bytes }).catch(() => undefined);
  }

  async kill(): Promise<void> { await call('pty_kill', { id: this.id }); }
  async getCwd(): Promise<string | null> { return call<string | null>('pty_cwd', { id: this.id }); }
}

function listenOnce<T>(event: string, cb: (payload: T) => void): () => void {
  let disposed = false;
  let unlisten: (() => void) | undefined;
  void listen<T>(event, (e) => { if (!disposed) cb(e.payload); }).then((off) => {
    if (disposed) off(); else unlisten = off;
  }).catch(() => undefined);
  return () => { disposed = true; unlisten?.(); };
}

export function createTauriBackend(): Backend {
  return {
    kind: 'tauri', platform: 'windows',
    listProfiles: () => call<ProfileDef[]>('list_profiles'),
    async spawn(o: SpawnOptions): Promise<PtyHandle> {
      const handle = new TauriPtyHandle();
      handle.id = await call<string>('pty_spawn', { opts: o, onData: handle.dataChannel, onExit: handle.exitChannel });
      return handle;
    },
    git: {
      status: (cwd, opts) => call<GitStatus | null>('git_status', { cwd, opts }),
      branches: (cwd) => call<GitBranchInfo[]>('git_branches', { cwd }),
      log: (cwd, limit, opts) => call<GitLogEntry[]>('git_log', { cwd, limit, opts }),
      diff: (cwd, path, staged, opts) => call<string>('git_diff', { cwd, path, staged, opts }),
      stage: (cwd, paths) => call<void>('git_stage', { cwd, paths }),
      unstage: (cwd, paths) => call<void>('git_unstage', { cwd, paths }),
      commit: (cwd, message, amend) => call<void>('git_commit', { cwd, message, amend }),
      checkout: (cwd, ref, opts) => call<void>('git_checkout', { cwd, ref, opts }),
      show: (cwd, hash) => call<string>('git_show', { cwd, hash }),
    },
    storage: {
      load: (key) => call<string | null>('storage_load', { key }),
      save: (key, value) => call<void>('storage_save', { key, value }),
    },
    clipboard: { readText: () => readClipboard(), writeText: (text) => writeClipboard(text) },
    window: {
      minimize: () => call<void>('window_minimize'),
      toggleMaximize: () => call<void>('window_toggle_maximize'),
      close: () => call<void>('window_close'),
      isMaximized: () => call<boolean>('window_is_maximized'),
      setAlwaysOnTop: (value) => call<void>('window_set_always_on_top', { value }),
      startDragging: () => call<void>('window_start_dragging'),
      onMaximizeChange: (cb) => listenOnce<boolean>('maximize-change', cb),
    },
    system: {
      async openExternal(url) {
        const parsed = new URL(url);
        if (!['http:', 'https:', 'mailto:'].includes(parsed.protocol)) throw new Error('Only http, https and mailto links can be opened');
        await openUrl(parsed);
      },
      appVersion: () => call<string>('app_version'),
      dataDir: () => call<string | null>('data_dir'),
      explorerIntegration: {
        supported: true,
        status: () => call<boolean>('explorer_status'),
        set: (enabled) => call<void>('explorer_set', { enabled }),
        path: () => call<string>('explorer_path'),
      },
      onOpenRequest: (cb) => {
        const off = listenOnce<{ cwd?: string; profileId?: string }>('open-request', cb);
        void call<{ cwd?: string; profileId?: string }[]>('open_requests_take').then((requests) => requests.forEach(cb)).catch(() => undefined);
        return off;
      },
    },
  };
}
