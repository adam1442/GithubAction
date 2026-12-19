// THE BACKEND CONTRACT — documented in docs/BACKEND_CONTRACT.md. Stage 07 implements it 1:1 in Rust.
export interface ProfileDef {
  id: string;
  name: string;
  kind: 'pwsh' | 'powershell' | 'cmd' | 'gitbash' | 'wsl' | 'custom';
  command: string;
  args: string[];
  cwd?: string;
  env?: Record<string, string>;
  icon?: string;
  color?: string;
  detected: boolean;
  /** Stage 02 (optional, additive): accent colour, theme override, font-size override, hidden from the new-tab dropdown. */
  accent?: string;
  themeId?: string;
  fontSize?: number;
  hidden?: boolean;
  /** Fix 01 (additive): set by the UI after PowerShell crashed with the WinGet module signature; forces the compatibility guard for this profile. */
  guardOverride?: boolean;
}

export interface SpawnOptions {
  profileId: string;
  cwd?: string;
  cols: number;
  rows: number;
  env?: Record<string, string>;
  /** Stage 02 (additive): inline profile for frontend-owned (custom/overridden) profiles; backends must prefer it over `profileId` lookup. */
  profile?: ProfileDef;
  /** Fix 01 (additive): stable per-pane UUID, exported to the shell as `WT_SESSION`. */
  sessionId?: string;
  /** Fix 02 (additive, diagnostics only): why this PTY exists (restore|default|new-tab|split|duplicate|open-request|cli|recovery) and where `cwd` came from (osc|pty_cwd|profile|home|request|fallback). */
  origin?: string;
  cwdSource?: string;
}

/** Fix 03: Rust's view of a PTY (`pty_state`). */
export interface PtyState {
  running: boolean;
  lastExit: number | null;
  lastDurationMs: number | null;
  commands: number;
  mode: 'active' | 'background' | 'stalled';
  queued: number;
  unacked: number;
  totalIn: number;
  totalOut: number;
  totalAcked: number;
  stalls: number;
  capHits: number;
}

/** Fix 03: OSC 133 C / D as seen by the backend itself (arrives even while the page is throttled). */
export type PtyCommandEvent = { kind: 'started' } | { kind: 'finished'; exitCode: number | null; durationMs: number };

export interface PtyHandle {
  id: string;
  onData(cb: (data: Uint8Array) => void): () => void;
  onExit(cb: (code: number | null) => void): () => void;
  write(data: string | Uint8Array): void;
  resize(cols: number, rows: number): void;
  /** Flow control: call with the byte length after xterm's write callback fired. */
  ack(bytes: number): void;
  /** Fix 03 (desktop): the page is alive again — flush the backend's background queue. */
  resume?(): void;
  /** Fix 03 (desktop): running flag + flow counters from Rust. */
  state?(): Promise<PtyState | null>;
  /** Fix 03 (desktop): command started / finished according to the backend's own OSC 133 scanner. */
  onCommand?(cb: (e: PtyCommandEvent) => void): () => void;
  kill(): Promise<void>;
  getCwd(): Promise<string | null>;
  /** Fix 02 (additive): the directory the backend actually started the shell in (validated; may differ from the request). */
  readonly usedCwd?: string;
}

export interface GitFileChange {
  path: string;
  origPath?: string;
  index: string;
  worktree: string;
  kind: 'modified' | 'added' | 'deleted' | 'renamed' | 'untracked' | 'conflicted' | 'typechange';
}

export interface GitStatus {
  root: string;
  branch: string | null;
  upstream?: string;
  ahead: number;
  behind: number;
  detached: boolean;
  staged: GitFileChange[];
  unstaged: GitFileChange[];
  untracked: GitFileChange[];
  conflicted: GitFileChange[];
  stashCount: number;
  operation?: 'merge' | 'rebase' | 'cherry-pick' | 'bisect';
  /** Short hash of HEAD when `detached` (Stage 05, additive). */
  head?: string;
  /** Number of entries dropped because `GitStatusOptions.limit` was reached (Stage 05, additive). */
  truncated?: number;
}

/** Stage 05 (additive). Rust: `--untracked-files=<untracked>`, `--ignore-submodules=all` when `ignoreSubmodules`, entries beyond `limit` are counted in `truncated`. */
export interface GitStatusOptions { untracked?: 'normal' | 'all' | 'no'; limit?: number; ignoreSubmodules?: boolean }
export interface GitLogOptions { all?: boolean }

export interface GitBranchInfo { name: string; current: boolean; remote: boolean; upstream?: string; ahead?: number; behind?: number; subject?: string }
export interface GitLogEntry {
  hash: string;
  short: string;
  parents: string[];
  refs: string[];
  /** Author name (`%an`). */
  author: string;
  email?: string;
  /** Strict ISO 8601 author date (`%aI`). */
  date: string;
  subject: string;
}

export interface Backend {
  readonly kind: 'mock' | 'tauri';
  readonly platform: 'windows' | 'web';
  listProfiles(): Promise<ProfileDef[]>;
  spawn(o: SpawnOptions): Promise<PtyHandle>;
  git: {
    status(cwd: string, opts?: GitStatusOptions): Promise<GitStatus | null>;
    branches(cwd: string): Promise<GitBranchInfo[]>;
    log(cwd: string, limit: number, opts?: GitLogOptions): Promise<GitLogEntry[]>;
    /** `opts.context` → `-U<n>` (Stage 05, additive). An untracked `path` yields a new-file diff (`--no-index /dev/null`). */
    diff(cwd: string, path?: string, staged?: boolean, opts?: { context?: number }): Promise<string>;
    stage(cwd: string, paths: string[]): Promise<void>;
    unstage(cwd: string, paths: string[]): Promise<void>;
    commit(cwd: string, message: string, amend?: boolean): Promise<void>;
    checkout(cwd: string, ref: string, opts?: { create?: boolean }): Promise<void>;
    /** Stage 05: patch of one commit (`git show --format= --patch`). Empty for merges. */
    show(cwd: string, hash: string): Promise<string>;
  };
  storage: { load(key: string): Promise<string | null>; save(key: string, value: string): Promise<void> };
  clipboard: { readText(): Promise<string>; writeText(t: string): Promise<void> };
  window: {
    minimize(): Promise<void>;
    toggleMaximize(): Promise<void>;
    close(): Promise<void>;
    isMaximized(): Promise<boolean>;
    setAlwaysOnTop(v: boolean): Promise<void>;
    startDragging(): Promise<void>;
    onMaximizeChange(cb: (m: boolean) => void): () => void;
    /** Fix 03 (desktop): a close was requested while commands run; answer with `closePromptAck`, then `closeForce` on confirm. */
    onCloseRequested?(cb: (e: { running: number }) => void): () => void;
    closePromptAck?(): Promise<void>;
    closeForce?(): Promise<void>;
    /** Stage 07 (additive, desktop only): Acrylic/Mica behind a translucent window. */
    setEffect?(effect: 'none' | 'acrylic' | 'mica'): Promise<void>;
    /** Fix 01 (additive, desktop only): native shadow + Windows 11 DWM corners for `appearance.cornerStyle`. */
    setCornerStyle?(style: 'auto' | 'rounded' | 'square'): Promise<void>;
  };
  system: {
    openExternal(url: string): Promise<void>;
    appVersion(): Promise<string>;
    dataDir(): Promise<string | null>;
    explorerIntegration: { supported: boolean; status(): Promise<boolean>; set(enabled: boolean): Promise<void> };
    onOpenRequest(cb: (r: { cwd?: string; profileId?: string }) => void): () => void;
    /** Fix 02 (additive, desktop only): the request of the very first launch (`--cwd` / folder argument), handed over once BEFORE the startup workspace is decided. */
    takeInitialOpenRequest?(): Promise<{ cwd?: string; profileId?: string } | null>;
    /** Fix 02 (additive, desktop only): writes `startup: kind=… tabs=…` to the spawn log. */
    logStartup?(kind: string, tabs: number): void;
    /** Stage 07 (additive, desktop only): path of the running exe (shown next to the Explorer integration switch). */
    exePath?(): Promise<string | null>;
    /** Fix 01 (additive, desktop only): opens `<dataDir>/logs` (or the data folder) in Explorer. */
    openPath?(target: 'logs' | 'data'): Promise<void>;
    /** Stage 07 (additive, desktop only): the frontend painted for the first time, so the native window may be shown. */
    appReady?(): Promise<void>;
    /** Fix 03 (desktop): the page's visibility / focus (secondary signal for the backend's flow control). */
    setUiState?(visible: boolean, focused: boolean): void;
    /** Fix 03 (desktop): forwards a frontend error to KekenikData/logs/app.log. */
    logFrontend?(level: string, message: string): void;
    /** Stage 07 (additive, desktop only): files/folders dropped on the window; `pos` is in physical pixels. */
    /** Stage 07 (additive, desktop only): for each path, whether it is a directory. */
    pathKinds?(paths: string[]): Promise<boolean[]>;
    onFileDrop?(cb: (paths: string[], pos: { x: number; y: number }) => void): () => void;
  };
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
    __kekenikDebug?: Record<string, unknown>;
  }
}
