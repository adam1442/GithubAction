import { invoke, Channel } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import type { Backend, GitBranchInfo, GitLogEntry, GitStatus, ProfileDef, PtyCommandEvent, PtyHandle, PtyState, SpawnOptions } from './types';

/**
 * Desktop backend: implements docs/BACKEND_CONTRACT.md on top of the Rust commands in src-tauri/src/commands/*.
 * PTY output arrives as raw bytes on a `Channel` (no JSON/base64); the exit notice travels on the SAME channel as
 * `{ exit: code }`, so it can never overtake the last bytes of output.
 */

const encoder = new TextEncoder();

/** Rust rejects with a plain string; the contract wants `Error` instances with readable messages. */
async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (err) {
    throw err instanceof Error ? err : new Error(typeof err === 'string' ? err : JSON.stringify(err));
  }
}

function toBytes(m: unknown): Uint8Array | null {
  if (m instanceof ArrayBuffer) return new Uint8Array(m);
  if (ArrayBuffer.isView(m)) return new Uint8Array(m.buffer, m.byteOffset, m.byteLength);
  if (Array.isArray(m)) return Uint8Array.from(m as number[]);
  return null;
}

function concat(parts: Uint8Array[]): Uint8Array {
  if (parts.length === 1) return parts[0];
  let size = 0;
  for (const p of parts) size += p.length;
  const out = new Uint8Array(size);
  let at = 0;
  for (const p of parts) { out.set(p, at); at += p.length; }
  return out;
}

/** Sync unsubscribe for Tauri's async `listen`. */
function subscribe<T>(event: string, cb: (payload: T) => void): () => void {
  let off: (() => void) | null = null;
  let dead = false;
  void listen<T>(event, (e) => cb(e.payload)).then((un) => { if (dead) un(); else off = un; });
  return () => { dead = true; off?.(); };
}

/** Backend-side OSC 133 C / D, dispatched per PTY id (one global listener pair). */
const commandHandlers = new Map<string, Set<(e: PtyCommandEvent) => void>>();
let commandListening = false;
function listenCommands(): void {
  if (commandListening) return;
  commandListening = true;
  subscribe<{ id: string }>('command-started', (p) => commandHandlers.get(p.id)?.forEach((cb) => cb({ kind: 'started' })));
  subscribe<{ id: string; exitCode: number | null; durationMs: number }>('command-finished', (p) => commandHandlers.get(p.id)?.forEach((cb) => cb({ kind: 'finished', exitCode: p.exitCode, durationMs: p.durationMs })));
}

async function spawnPty(o: SpawnOptions): Promise<PtyHandle> {
  const channel = new Channel<unknown>();
  const dataCbs = new Set<(d: Uint8Array) => void>();
  const exitCbs = new Set<(c: number | null) => void>();
  const exitWaiters: (() => void)[] = [];
  let backlog: Uint8Array[] = [];
  let exited = false;
  let exitCode: number | null = null;

  let usedCwd: string | undefined;
  channel.onmessage = (m) => {
    const bytes = toBytes(m);
    if (bytes) {
      if (dataCbs.size === 0) backlog.push(bytes);
      else for (const cb of [...dataCbs]) cb(bytes);
      return;
    }
    if (m && typeof m === 'object' && 'cwd' in m) {
      const c = (m as { cwd: unknown }).cwd;
      if (typeof c === 'string') usedCwd = c;
      return;
    }
    if (m && typeof m === 'object' && 'exit' in m) {
      const code = (m as { exit: number | null }).exit;
      exited = true;
      commandHandlers.delete(id);
      exitCode = typeof code === 'number' ? code : null;
      for (const cb of [...exitCbs]) cb(exitCode);
      exitCbs.clear();
      for (const w of exitWaiters.splice(0)) w();
    }
  };

  const id = await call<string>('pty_spawn', {
    opts: { profileId: o.profileId, cwd: o.cwd, cols: o.cols, rows: o.rows, env: o.env, profile: o.profile, sessionId: o.sessionId, origin: o.origin, cwdSource: o.cwdSource },
    onEvent: channel,
  });

  listenCommands();

  // ordered, coalesced writes: one invoke in flight, everything typed meanwhile goes out as one buffer
  let queue: Uint8Array[] = [];
  let sending = false;
  const flushWrites = async (): Promise<void> => {
    if (sending) return;
    sending = true;
    try {
      while (queue.length && !exited) {
        const chunk = concat(queue);
        queue = [];
        await invoke('pty_write', chunk, { headers: { 'x-pty-id': id } });
      }
    } catch {
      queue = [];
    } finally {
      sending = false;
    }
  };

  // acks are summed per microtask: xterm acknowledges per chunk, the backend only needs the running total (no timers: a hidden page throttles them)
  let ackPending = 0;
  let ackScheduled = false;
  const flushAck = (): void => {
    ackScheduled = false;
    const bytes = ackPending;
    ackPending = 0;
    if (bytes > 0 && !exited) void invoke('pty_ack', { id, bytes }).catch(() => undefined);
  };

  let lastSize = `${o.cols}x${o.rows}`;

  return {
    id,
    get usedCwd() { return usedCwd; },
    onData(cb) {
      dataCbs.add(cb);
      if (backlog.length) {
        const pending = backlog;
        backlog = [];
        queueMicrotask(() => { for (const chunk of pending) cb(chunk); });
      }
      return () => { dataCbs.delete(cb); };
    },
    onExit(cb) {
      if (exited) {
        queueMicrotask(() => cb(exitCode));
        return () => undefined;
      }
      exitCbs.add(cb);
      return () => { exitCbs.delete(cb); };
    },
    write(data) {
      if (exited) return;
      queue.push(typeof data === 'string' ? encoder.encode(data) : data);
      void flushWrites();
    },
    resize(cols, rows) {
      // a hidden / collapsed pane reports 0×0 or 1×N: never reflow the console with that
      if (!Number.isFinite(cols) || !Number.isFinite(rows) || cols < 2 || rows < 1) return;
      const key = `${cols}x${rows}`;
      if (exited || key === lastSize) return;
      lastSize = key;
      void invoke('pty_resize', { id, cols, rows }).catch(() => undefined);
    },
    ack(bytes) {
      ackPending += bytes;
      if (!ackScheduled) { ackScheduled = true; queueMicrotask(flushAck); }
    },
    resume() { if (!exited) void invoke('pty_resume', { id }).catch(() => undefined); },
    async state() {
      if (exited) return null;
      try { return await invoke<PtyState | null>('pty_state', { id }); } catch { return null; }
    },
    onCommand(cb) {
      let set = commandHandlers.get(id);
      if (!set) { set = new Set(); commandHandlers.set(id, set); }
      set.add(cb);
      return () => { commandHandlers.get(id)?.delete(cb); };
    },
    async kill() {
      if (exited) return;
      const done = new Promise<void>((resolve) => { exitWaiters.push(resolve); });
      try { await invoke('pty_kill', { id }); } catch { /* already gone */ }
      await Promise.race([done, new Promise<void>((resolve) => { window.setTimeout(resolve, 1500); })]);
    },
    async getCwd() {
      if (exited) return null;
      try { return await invoke<string | null>('pty_cwd', { id }); } catch { return null; }
    },
  };
}


export function createTauriBackend(): Backend {
  return {
    kind: 'tauri',
    platform: 'windows',
    listProfiles: () => call<ProfileDef[]>('list_profiles'),
    spawn: spawnPty,
    git: {
      status: (cwd, opts) => call<GitStatus | null>('git_status', { cwd, opts }),
      branches: (cwd) => call<GitBranchInfo[]>('git_branches', { cwd }),
      log: (cwd, limit, opts) => call<GitLogEntry[]>('git_log', { cwd, limit, all: opts?.all }),
      diff: (cwd, path, staged, opts) => call<string>('git_diff', { cwd, path, staged, context: opts?.context }),
      stage: (cwd, paths) => call<void>('git_stage', { cwd, paths }),
      unstage: (cwd, paths) => call<void>('git_unstage', { cwd, paths }),
      commit: (cwd, message, amend) => call<void>('git_commit', { cwd, message, amend }),
      checkout: (cwd, ref, opts) => call<void>('git_checkout', { cwd, reference: ref, create: opts?.create }),
      show: (cwd, hash) => call<string>('git_show', { cwd, hash }),
    },
    storage: {
      load: (key) => call<string | null>('storage_load', { key }),
      save: (key, value) => call<void>('storage_save', { key, value }),
    },
    clipboard: {
      readText: () => call<string>('clipboard_read'),
      writeText: (text) => call<void>('clipboard_write', { text }),
    },
    window: {
      minimize: () => call<void>('win_minimize'),
      toggleMaximize: () => call<void>('win_toggle_maximize'),
      close: () => call<void>('win_close'),
      isMaximized: () => call<boolean>('win_is_maximized'),
      setAlwaysOnTop: (onTop) => call<void>('win_set_always_on_top', { onTop }),
      startDragging: () => call<void>('win_start_dragging'),
      onMaximizeChange: (cb) => subscribe<boolean>('maximize-change', cb),
      onCloseRequested: (cb) => subscribe<{ running: number }>('close-requested', cb),
      closePromptAck: () => call<void>('close_prompt_ack'),
      closeForce: () => call<void>('win_close_force'),
      setEffect: (effect) => call<void>('set_window_effect', { effect }),
      setCornerStyle: (style) => call<void>('set_corner_style', { style }),
    },
    system: {
      openExternal: (url) => call<void>('open_external', { url }),
      appVersion: () => call<string>('app_version'),
      dataDir: () => call<string | null>('data_dir'),
      exePath: () => call<string | null>('exe_path'),
      openPath: (target) => call<void>('open_data_path', { target }),
      appReady: () => call<void>('app_ready'),
      setUiState: (visible, focused) => { void invoke('pty_set_ui_state', { visible, focused }).catch(() => undefined); },
      logFrontend: (level, message) => { void invoke('log_frontend', { level, message }).catch(() => undefined); },
      pathKinds: (paths) => call<boolean[]>('paths_are_dirs', { paths }),
      explorerIntegration: {
        supported: true,
        status: () => call<boolean>('explorer_status'),
        set: (enabled) => call<void>('explorer_set', { enabled }),
      },
      onOpenRequest(cb) { return subscribe<{ cwd?: string; profileId?: string }>('open-request', cb); },
      // the first launch's request is taken before the startup workspace is decided (never as a late extra tab)
      takeInitialOpenRequest: () => call<{ cwd?: string; profileId?: string } | null>('take_initial_open_request').catch(() => null),
      logStartup: (kind, tabs) => { void call<void>('log_startup', { kind, tabs }).catch(() => undefined); },
      onFileDrop(cb) {
        let off: (() => void) | null = null;
        let dead = false;
        void getCurrentWebview()
          .onDragDropEvent((e) => { if (e.payload.type === 'drop') cb(e.payload.paths, { x: e.payload.position.x, y: e.payload.position.y }); })
          .then((un) => { if (dead) un(); else off = un; });
        return () => { dead = true; off?.(); };
      },
    },
  };
}
