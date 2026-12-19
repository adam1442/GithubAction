# Backend contract

Source of truth: `src/backend/types.ts`. The UI only talks to `Backend` (via `getBackend()`); it never touches Tauri or the Mock directly.
Stage 07 implements this 1:1 in Rust (Tauri 2 commands + events). Extensions must be **appended** here, never breaking.

`getBackend()` returns the Tauri backend when `window.__TAURI_INTERNALS__` exists, otherwise the Mock backend.

## Conventions
- All methods are async unless stated. Errors reject with an `Error` whose `message` is human readable (shown as a toast).
- Binary PTY data is `Uint8Array` (UTF-8 bytes, split anywhere — consumers must tolerate partial sequences).
- Paths are native strings (Windows `C:\…` in Tauri; POSIX in Mock). The Mock git/fs use POSIX paths.
- Subscriptions (`onData`, `onExit`, `onMaximizeChange`, `onOpenRequest`) return an unsubscribe function.

## `kind` / `platform`
`kind: 'mock' | 'tauri'`, `platform: 'windows' | 'web'`.

## Profiles
`listProfiles(): Promise<ProfileDef[]>` — detected shells (PowerShell 7, Windows PowerShell, cmd, Git Bash, WSL distros) + user-defined (`kind:'custom'`).
`ProfileDef { id, name, kind, command, args, cwd?, env?, icon?, color?, detected }`. `icon` is a key of `src/ui/icons.ts`. Order = display order; first detected = default.

## PTY
`spawn(o: SpawnOptions): Promise<PtyHandle>` — `{ profileId, cwd?, cols, rows, env? }`. Rejects with `Unknown profile`, `Executable not found: <path>`, or `Spawn failed: <os error>`.

`PtyHandle`
| member | semantics |
|---|---|
| `id` | opaque unique string |
| `onData(cb)` | raw output bytes. Never invoked before the caller had a chance to subscribe (backend buffers until first subscriber). |
| `onExit(cb)` | exactly once; exit code or `null` when killed/unknown. After it fires, `write/resize` are no-ops. |
| `write(data)` | string (UTF-8 encoded by the backend) or bytes. Fire-and-forget, ordered. |
| `resize(cols, rows)` | ConPTY resize; ignore if unchanged. |
| `ack(bytes)` | flow control, see below. |
| `kill()` | terminate process tree; resolves after exit was emitted. |
| `getCwd()` | current working directory of the shell if known (OSC 7 / process query), else `null`. |

### Flow control (mandatory)
The frontend calls `ack(n)` with the **byte length of each `onData` chunk after xterm's `write` callback fired**.
The backend tracks `unacked = sent − acked` and **pauses reading the PTY when `unacked > 128 KB`** (`FLOW_LIMIT`), resuming when it drops to ≤ 128 KB. This keeps `flood`-style output from exhausting memory and keeps the UI responsive. The Mock implements the same rule (`mockPty.ts`).

## Git (Stage 05 uses it; Mock backs it with `fakeGit.ts`)
`status(cwd): GitStatus | null` (`null` = not a repository). `branches(cwd)`, `log(cwd, limit)`, `diff(cwd, path?, staged?)` (unified diff text), `stage/unstage(cwd, paths)`, `commit(cwd, message, amend?)`, `checkout(cwd, ref)`.
Errors: `Not a git repository`, `nothing to commit`, git's stderr first line for everything else. Implementations should shell out to `git` with `--no-optional-locks` and `-c core.quotepath=false`.
`GitFileChange.index/worktree` are the two porcelain-v1 status letters; `kind` is the normalised meaning.

## Storage
`storage.load(key) → string | null`, `storage.save(key, value)`. Tauri: JSON files in the app data dir (`dataDir()`); Mock: `localStorage` (`kekenik.` prefix) with in-memory fallback. Values are opaque strings (callers JSON-encode).

## Clipboard
`readText()`, `writeText(t)`. Mock falls back to an in-memory copy when the browser blocks access.

## Window
`minimize`, `toggleMaximize`, `close`, `isMaximized`, `setAlwaysOnTop(v)`, `startDragging()`, `onMaximizeChange(cb)`.
Drag regions use the `data-tauri-drag-region` attribute; double-click on a drag region toggles maximize.
Mock: simulated window (CSS). `minimize` animates away and returns after 650 ms; `close` shows a "Window closed — Reopen" screen.

## System
`openExternal(url)` (http/https/mailto only), `appVersion()`, `dataDir()` (`null` in web), `explorerIntegration { supported, status(), set(enabled) }` (Windows context-menu entry; Mock: `supported:false`), `onOpenRequest(cb)` — fired when a second instance / Explorer asks to open `{ cwd?, profileId? }`.

## Events summary
`PtyHandle.onData`, `PtyHandle.onExit`, `window.onMaximizeChange`, `system.onOpenRequest`.

## Change log
- Stage 01: initial contract.
- Stage 02 (additive, nothing removed):
  - `ProfileDef` gains optional `accent?`, `themeId?`, `fontSize?`, `hidden?` (UI-owned; backends may ignore them).
  - `SpawnOptions.profile?: ProfileDef` — the frontend owns custom profiles and detected-profile overrides, so it passes the *resolved* profile inline.
    **Backends must prefer `profile.command/args/env/cwd` over a `profileId` lookup when present** (Mock does). `SpawnOptions.cwd` must be honoured
    (Mock: only if the fake directory exists; Tauri: ConPTY working directory, fall back to home when missing).
  - Storage keys used by the UI: `settings`, `profiles` (`{version:1, custom[], overrides{}, order[], defaultId?}`), `workspace`
    (`{version:1, activeTabId, tabs[{id,title,customTitle?,color?,icon?,root,focusedPaneId,zoomedPaneId?}], scrollback?{leafId:vt}}`),
    plus `*.corrupt` backups. Tauri maps each key to `<dataDir>/<key>.json` (e.g. `workspace.json`, `profiles.json`).
  - `window.close()` is now also invoked by the UI when the last tab/pane is closed.

## Stage 03 (additive, no contract break)
- Storage key `settings` now holds **schema v2** (`version: 2`, see `app/settingsSchema.ts`); v1 payloads are migrated on load. Custom themes are stored inside it (`customThemes`). The Rust backend only stores the string.
- Settings the **native shell must honour** (Stage 06): `confirmClose` (ask before closing with running children), `backgroundBlur` + `windowOpacity` (Mica/Acrylic + transparent window; web preview ignores blur), `startDirectory` (used as `SpawnOptions.cwd` fallback — already applied by the frontend).
- Mock shell gained `build [--fail]` and `serve` (deliberately uncoloured output to exercise the highlighter).

## Stage 04 note
No change to `types.ts`. File links (`path:line:col`) currently show a toast in the Mock; Stage 06/07 should add `system.openPath(path, line?, col?)` (append-only) and `TerminalView.openFile` will call it instead of `openExternal(path)`.


## Stage 05 — Git semantics (additive; Stage 07 implements this in Rust with the `git` CLI)
Types changed (all optional / backwards compatible): `git.status(cwd, opts?: GitStatusOptions)`, `git.log(cwd, limit, opts?: {all?})`,
`git.diff(cwd, path?, staged?, opts?: {context?})`, `git.checkout(cwd, ref, opts?: {create?})`, **new** `git.show(cwd, hash)`;
`GitStatus` gains `head?` (short oid when detached) and `truncated?` (entries dropped by `limit`); `GitBranchInfo` gains `upstream? ahead? behind? subject?`;
`GitLogEntry.author` is the author *name* (`%an`), new `email?`, `date` is strict ISO-8601 (`%aI`).
Settings stored for the Rust side: `gitPath` (empty = `git` from PATH), `gitMaxFiles` (→ `limit`), `gitIgnoreSubmodules`.

### Process rules (every call)
- Command prefix: `git --no-optional-locks -c core.quotepath=false -c color.ui=never -c i18n.logOutputEncoding=UTF-8 <subcommand …>`;
  env `GIT_OPTIONAL_LOCKS=0`, `GIT_TERMINAL_PROMPT=0`, `GCM_INTERACTIVE=never`, `LC_ALL=C` (stable English error text; paths and messages stay UTF-8).
- cwd = the requested directory. Windows: spawn with `CREATE_NO_WINDOW` (0x08000000), stdin = null (except `commit`), stdout/stderr piped.
- **Timeout 10 s** → kill the process tree, reject `git timed out after 10 s`. Binary missing → reject `Git executable not found` (mention Settings → Git).
- Output is decoded as UTF-8 (lossy). `-z` records are NUL separated and *not* quoted/escaped.
- Errors: any non-zero exit → reject with the first non-empty stderr line. Special cases: not a repository → `status` resolves `null`, all other methods reject `Not a git repository`;
  nothing staged → `nothing to commit`. The frontend serialises/coalesces status calls per repository; the backend must never hold index locks (`--no-optional-locks`).
- Network commands (`fetch`/`pull`/`push`) are **not** in the contract: the UI types them into the user's terminal so credentials prompts and progress are visible.

### Methods
| method | command(s) | parsing / notes |
|---|---|---|
| `status` | `git rev-parse --show-toplevel` (root; exit 128 → `null`), then `git status --porcelain=v2 -b -z --untracked-files=<normal\|all\|no> [--ignore-submodules=all]` | Header records `# branch.oid`, `# branch.head` (`(detached)` → `branch:null`, `head` = first 7 of oid), `# branch.upstream`, `# branch.ab +A -B`. Entries: `1 XY …path`, `2 XY …path\0origPath` (rename/copy, `origPath` set), `u XY …path` → `conflicted`, `? path` → `untracked` (index=worktree=`?`), `! path` ignored (skipped). `.` in XY becomes a space (porcelain-v1 letters). A file with X≠' ' goes to `staged`, with Y≠' ' to `unstaged` (both when `MM`). Stop after `limit` entries (default unlimited), counting the rest in `truncated`. `stashCount`: line count of `$(git rev-parse --git-path logs/refs/stash)` (0 when missing). `operation`: exists `MERGE_HEAD` → merge, `rebase-merge/` or `rebase-apply/` → rebase, `CHERRY_PICK_HEAD` → cherry-pick, `BISECT_LOG` → bisect (resolve with `git rev-parse --git-path`). `kind`: M modified, A added, D deleted, R/C renamed, T typechange, `?` untracked, U* / *U / AA / DD conflicted. |
| `branches` | `git branch --all --format=%(HEAD)%00%(refname)%00%(refname:short)%00%(upstream:short)%00%(upstream:track,nobracket)%00%(contents:subject)` | Skip `*/HEAD`. `remote` = refname starts with `refs/remotes/`. `track` like `ahead 2, behind 1` → numbers. Detached HEAD line has an empty refname → skipped. |
| `log` | `git log --format=%H%x1f%P%x1f%D%x1f%an%x1f%ae%x1f%aI%x1f%s%x1e --date-order -n <limit> [--all --exclude=refs/stash]` | Records split on `\x1e`, fields on `\x1f`; `parents` split on space; `refs` = `%D` split on `, ` (keeps `HEAD -> main`, `tag: v1`, `origin/main`). `short` = first 7 of hash. `all:true` powers the History graph. |
| `diff` | tracked: `git diff --no-color --no-ext-diff [--cached] [-U<context>] [-- <path>]`; untracked `path`: `git diff --no-color --no-ext-diff --no-index [-U<n>] -- /dev/null <path>` (exit 1 = success, use `NUL` on Windows if `/dev/null` fails) | Returns raw unified text. Without `path`, untracked files are not included. Binary files yield `Binary files … differ`. |
| `show` | `git show --format= --no-color --no-ext-diff --patch <hash>` | Raw unified text (merges: whatever git prints, usually empty). |
| `stage` | `git add -A -- <paths>` | `.` is allowed. Staging a conflicted path marks it resolved. |
| `unstage` | `git restore --staged -- <paths>` (repo without commits: `git rm --cached -r -- <paths>`) | |
| `commit` | `git commit [--amend] -F -` (message on stdin, UTF-8, no BOM) | Hooks run. During a merge with all conflicts staged this concludes the merge. Not `--no-verify`. |
| `checkout` | `create:true` → `git checkout -b <ref>`; ref = remote branch `origin/x` → `git checkout --track origin/x`; ref = commit/tag → `git checkout --detach <ref>`; else `git checkout <ref>` | Local changes that would be overwritten → git's own message (first stderr line `error: Your local changes…`). |

### Shell integration (frontend side, implemented in Stage 05)
The frontend consumes OSC 7 (`file://host/path`, `/C:/x` → `C:\x`), OSC 9;9 (`9;"path"`), OSC 133 `A`/`B`/`C`/`D[;code]` and titles (OSC 0/2).
Scripts live in `shell-integration/` (PowerShell 5.1/7, bash, cmd PROMPT line). Stage 07 must inject them when spawning the matching profile
(`pwsh -NoExit -Command ". '<resources>/shell-integration/kekenik.ps1'"`, `bash --rcfile <(…)` / `BASH_ENV`, `cmd /k PROMPT …`) and set `TERM_PROGRAM=Kekenik`.
`PtyHandle.getCwd()` stays the fallback for shells without integration. WSL: OSC 7 carries a Linux path — map it to `\\wsl$\<distro>\…` before using it as a `git` cwd (or run `wsl.exe git`).
Mock: spawns shells in `~/projects/kekenik-terminal` (the only fake repository) when no `cwd` is given, so the preview shows git immediately.

## Stage 06 — flow control, visibility, robustness (append-only)
**Flow control (normative for the Rust backend).** The frontend queues PTY packets and hands xterm ≤ 64 KB per write, once per animation frame
(a one-shot timer while hidden). `pty.ack(n)` is called from xterm's write callback with the byte count of that chunk, i.e. AFTER the parser consumed it.
The backend must stop reading from the PTY when `sent − acked > 128 KiB` and resume at ≤ 128 KiB (the mock does exactly this: `FLOW_LIMIT`).
Never drop data to catch up; never ack on the backend side. Ctrl+C (`\x03`) must be written to the PTY immediately even while paused.

**Visibility hook.** The host calls `window.onVisibilityChange(visible: boolean)` on minimize / hide / restore / show (Tauri: `window.eval("window.onVisibilityChange?.(false)")`
from the `WindowEvent`s `Focused`/`Minimized`/`Resized(0×0)` handlers). Hidden ⇒ the frontend pauses decorations, RTL overlay refresh, git refresh and sets
`html.is-host-hidden` (`body{display:none}` ⇒ xterm pauses rendering). PTY data keeps being delivered and buffered. Shown ⇒ ONE catch-up pass.
Browser builds use `visibilitychange`; both paths feed `app/visibility.ts`.

**Spawn failures.** `spawn()` must reject with an `Error` whose `message` is user-readable (e.g. `Could not start "x.exe": The system cannot find the file specified. (os error 2)`).
The pane shows a card with *Retry* (calls `spawn` again) and *Edit profile*. Mock trigger: a custom profile whose command is `missing`, `nonexistent` or `does-not-exist` (`.exe` optional).

**Large payloads.** Clipboard writes above 1 MB arrive as one string: the Tauri `clipboard.writeText` must accept multi-megabyte strings (stream through the plugin, no JSON size cap).
Pastes above 64 KB are sent to `pty.write` in 16 KB slices (bracketed markers sent once, as separate writes) — `write` must never block the IPC thread.

**Debug surface.** `window.__kekenikDebug` exists only with `?debug=1` or a dev build; the desktop build must not set that flag.


## Stage 07 — Rust implementation (additive; nothing above changed)
Optional members added to `types.ts` (desktop only, the Mock omits them): `window.setEffect?('none'|'acrylic'|'mica')`, `system.exePath?()`, `system.appReady?()`, `system.pathKinds?(paths)`, `system.onFileDrop?(cb)`.
New setting keys the Rust side **reads from `settings.json`**: `gitPath` (git exe), `shellIntegration` (default true), `explorerAutoRepair` (default true). Storage keys map to `<dataDir>/<key>.json` (`[A-Za-z0-9._-]` only).
`SpawnOptions.profile` is honoured first; Rust never needs the frontend's UI-only fields. PTY output = raw bytes on a `Channel`; the exit notice is JSON `{exit:number|null}` on the same channel.

| Contract member | Tauri command / event | Rust status |
|---|---|---|
| `listProfiles` | `list_profiles` (+ `refresh_profiles`) | implemented, detection UNVERIFIED on Windows |
| `spawn`, `PtyHandle.*` | `pty_spawn`, `pty_write` (raw body + `x-pty-id`), `pty_resize`, `pty_ack`, `pty_kill`, `pty_cwd` (always `null`; the UI tracks OSC 7/9;9) | core unit-tested on Linux; app layer UNVERIFIED |
| flow control | `FlowGate` 128 KiB, blocking wait in the reader | implemented + tested (`flow_gate_blocks_until_acked`, flood test) |
| `git.*` | `git_status/branches/log/diff/show/stage/unstage/commit/checkout` | implemented + tested against real git on Linux |
| `storage.*` | `storage_load/save` (atomic temp+rename) | implemented + tested |
| `clipboard.*` | `clipboard_read/write` (tauri-plugin-clipboard-manager, Rust side) | implemented, UNVERIFIED |
| `window.*` | `win_minimize/toggle_maximize/close/start_dragging/is_maximized/set_always_on_top`, event `maximize-change`, `set_window_effect`, `app_ready` | implemented, UNVERIFIED |
| `system.openExternal` | `open_external` (http/https/mailto, tauri-plugin-opener) | implemented, UNVERIFIED |
| `system.appVersion/dataDir/exePath` | `app_version`, `data_dir`, `exe_path` | implemented |
| `system.explorerIntegration` | `explorer_status`, `explorer_set` (HKCU) | implemented; core compiled for `x86_64-pc-windows-msvc` |
| `system.onOpenRequest` | event `open-request` + `take_initial_open_request` (first launch, taken once) | implemented, UNVERIFIED |
| `system.onFileDrop/pathKinds` | webview drag-drop event, `paths_are_dirs` | implemented, UNVERIFIED |
| visibility hook | `eval("window.onVisibilityChange(bool)")` from window events | implemented, UNVERIFIED |


## Fix 01 — additive members (nothing above changed)
- `SpawnOptions.sessionId?: string` — stable per-pane UUID; the backend exports it as `WT_SESSION` (generated when absent).
- `ProfileDef.guardOverride?: boolean` — set by the UI after a detected PowerShell WinGet-module crash; forces the PowerShell Compatibility Guard for that profile (wins over the setting).
- `window.setCornerStyle?('auto'|'rounded'|'square')` → command `set_corner_style`: Windows 11 → DWM corner preference; Windows 10 → native shadow only for `square`.
- `system.openPath?('logs'|'data')` → command `open_data_path`: opens `<dataDir>/logs` or `<dataDir>` in Explorer (no other path can be requested).
- Settings keys the Rust side reads from `settings.json`: `guardWinGetCommandNotFound` (`auto`|`on`|`off`, default `auto` = on), `diagnosticsLog` (default `true`), `cornerStyle` (`auto`|`rounded`|`square`, read at window creation).
- Spawn contract: the child inherits the complete parent environment (no clearing, case-insensitive names); the backend only adds `TERM_PROGRAM`, `TERM_PROGRAM_VERSION`, `COLORTERM`, `WT_SESSION` (+ `TERM` for bash / WSL / unknown shells, never for PowerShell or cmd), and removes `WEBVIEW2_*`. No Job Object unless built with `--features job-object`.
- Rust injects `window.__KEKENIK_ENV__ = {os:'win10'|'win11', build:number}` before page scripts (`initialization_script`).

## Fix 02 — additive members (nothing above changed)
- `SpawnOptions.origin?` (`restore|default|new-tab|split|duplicate|open-request|cli|recovery`) and `SpawnOptions.cwdSource?` (`osc|pty_cwd|profile|home|request|fallback`): diagnostics only; both are written to `spawn.log` (`spawn … origin=… cwd_source=…`). `PtyHandle.usedCwd?`: the directory the backend really started the shell in.
- **Used directory on the channel.** `pty_spawn` sends one JSON message `{ "cwd": "<path>" }` on the PTY channel *before the first data chunk* (Windows path, or the Linux path for a WSL `--cd`). The frontend stores it as the pane's cwd so the pane model stays truthful.
- **cwd validation (Rust).** `SpawnOptions.cwd` is expanded (`~`), `\\?\` stripped, must be absolute, and falls back to its **nearest existing ancestor**, then the profile's own directory, then `%USERPROFILE%`. The exe folder is never returned (relative paths like `.` are rejected for the same reason). UNC is accepted for PowerShell / WSL / custom shells only; cmd.exe and Git Bash get the home folder instead.
- **WSL rules.** A Linux path (`/home/x`, `~`) is passed to `wsl.exe --cd <path>` only (the process itself starts in a Windows directory). A Windows path is validated like any other and passed to `--cd` (wsl.exe accepts absolute Windows paths there). Frontend translation (`src/terminal/cwd.ts::resolveSpawnCwd`): Windows→WSL passes the Windows path; WSL→PowerShell/custom becomes `\\wsl.localhost\<distro>\…`; WSL→cmd / Git Bash falls back to home (with a toast).
- **Directory reports (OSC).** PowerShell: `ESC]9;9;"<ProviderPath>"ESC\` after every prompt (FileSystem provider only, not duplicated when the user's prompt, e.g. oh-my-posh, already emits it). Git Bash: OSC 7 (MSYS path) + `9;9` (`pwd -W`). WSL: `ESC]7;file://<WSL_DISTRO_NAME><PWD>ESC\`. cmd: `PROMPT $E]9;9;$P$E\…`. Parsers: `parseOsc7`, `parseOsc99`, `normalizeCwd` → `{path, kind:'win'|'wsl', distro?}`.
- `system.takeInitialOpenRequest?()` → command `take_initial_open_request`: the first launch's `--cwd`/folder request, taken **before** the startup workspace is decided (it is no longer delivered through `onOpenRequest`; that now only carries second-instance requests). Only an explicit `--cwd <dir>` / folder argument / `--profile` / `--new-tab` produces a request: the process's own working directory and the exe folder never do (`args::build_open_request`).
- `system.logStartup?(kind, tabs)` → command `log_startup`: appends `startup: kind=<clean|restore|openRequest> tabs=<n>` to `spawn.log`.
- `pty_cwd(id)` still returns `null` (reading the child's cwd from its PEB was **not** implemented: struct layouts could not be verified here). The frontend order is: shell-reported OSC cwd → `usedCwd` → profile start dir → home.
- Settings: `startupMode` (`clean` default | `restore`; migrated from the boolean `restoreSession`, settings version 3), `newTabDirectory` (`inherit` default | `profile` | `home`), `tabTitleFromCwd`, `showCwdInStatusBar`.
- Logging: shells that are killed because the app closes are logged as `exit pid=… closed-by-app after N ms` (no numeric code).
- PTYs are created at the pane's first real `fit()` size (hidden panes use the window's last fitted size), never at a guessed 80×24 / 158×29.


## Fix 03 — background-safe flow control (append-only)
Everything above still holds (`pty_ack(bytes)` semantics, raw output channel, `{exit}` message order). Additions:
- **Rust-authoritative flow** (`kekenik-core::flow::FlowController`): Active (window visible, ≤ 128 KB un-acked+queued) · Background (window minimised/hidden → nothing is pushed to the webview, the reader keeps draining the console into a per-PTY queue, cap `backgroundBufferMB`, default 64, max 512; only at the cap does the reader block) · Stalled (visible but no ack for 1500 ms while blocked → treated like Background until the next ack / `pty_resume`). Resume flushes the queue in ≤ 64 KB chunks, strictly in order, never dropping a byte.
- `pty_set_ui_state(visible, focused)` — secondary signal from the page (can only hide, never un-minimise). `pty_resume(id)` — page alive, flush now. `pty_state(id)` → `{running,lastExit,lastDurationMs,commands,mode,queued,unacked,totalIn,totalOut,totalAcked,stalls,capHits}` or `null`. `log_frontend(level,message)` → `logs/app.log`. `win_close_force`, `close_prompt_ack`.
- Events: `command-started {id}`, `command-finished {id,exitCode,durationMs}` (from Rust's own OSC 133 C/D scanner, works while the page is throttled), `close-requested {running}`.
- Frontend rule for any backend: the data path (`onData → term.write → ack`) must not use rAF / idle callbacks / timers / focus; while hidden, ack on receipt (bounded) is allowed.
- Settings keys read by Rust from `settings.json`: `keepRenderingActiveInBackground` (default true; WebView2 args, restart), `backgroundBufferMB`, `longCommandSeconds` (10), `notifyLongCommands` (true), `taskbarProgress` (false), `confirmClose`. Frontend-only: `osc52Write` (false).
- Optional `PtyHandle` members: `resume()`, `state()`, `onCommand()`. Mock backend implements none of them (OSC stream is the source); it adds the `npmsim` command and `?simulateHidden=1`.
