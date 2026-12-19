# HANDOFF

## Status
**Fix 02 complete** (on top of Fix 01 / Stage 07): (A) PowerShell profile loader rewritten — no command proxy, AST-neutralized WinGet import; (B) `On startup: clean | restore` replaces the ignored boolean; (C) new tab / split / duplicate / “+” menu open in the focused pane's directory.
Verified here: `tsc --noEmit`, `vite build` (web + `--mode desktop`), `npx tsx scripts/selfcheck.ts` (22 groups incl. ≥ 40 cwd cases, startup decision, settings migration), `scripts/check03.ts`, `check05.ts`, `scripts/smoke-cwd.ts` (mock shells → OSC → split/new tab), the **PowerShell test matrix under Linux pwsh 7.4.6** (`shell-integration/tests/test-profile-load.ps1`, all green), bash emission (WSL / MSYS fake `pwd -W` / Persian path).
**No Rust toolchain here → all Rust below is UNVERIFIED (never compiled).** Windows PowerShell 5.1 could not be run (script reviewed line by line for 5.1 syntax).

## What exists
Everything from Fix 01 / Stage 07 (docs/ARCHITECTURE.md, BACKEND_CONTRACT.md “Fix 01/02”). New: `src/terminal/cwd.ts`, `src/app/{startup,spawnCwd}.ts`, `src/styles/fix02.css`, `src/backend/mock/winPath.ts`, `shell-integration/tests/test-profile-load.ps1`, `scripts/smoke-cwd.ts`.

## Fix 02: what changed
**A — PowerShell** `shell-integration/kekenik.ps1` (version 3): `__kekenik_Sanitize` + `Invoke-KekenikProfileLoad` (both removed after use; invoked as `. Invoke-KekenikProfileLoad` so profiles define things in global scope). Only profiles containing `Microsoft.WinGet.CommandNotFound` (case-insens.) are parsed (`Parser.ParseInput`); every PipelineAst that has an `Import-Module`/`ipmo` element (also module-qualified) and the name → replaced by `$null = $null` + original newlines (descending offsets); `Import-Module A, <module>` → only the literal is swapped for `'Microsoft.PowerShell.Utility'`; the result is re-parsed (must stay error-free). Parse errors / nothing found → line fallback (comment the single line having Import-Module|ipmo + name; discarded if it breaks the parse); AllSigned → original. Copy in `<data>\cache\profiles\<sha256(path+text)>.ps1`, UTF-8 BOM, reused. Each load in try/catch → one yellow `Profile error in <path>: <msg>`. Data dir via `KEKENIK_DATA_DIR` (removed after reading); test hook `KEKENIK_PROFILE_PATHS` (`|` separated). Prompt wrapper installs after the profiles: order `133;D · 133;A · 9;9 (ST-terminated, FileSystem only; skipped when the user's prompt already emits 9;9) · prompt · 133;B`; `$LASTEXITCODE` set before and after the inner prompt.
Launcher unchanged (scriptblock form, `ps_quote` doubles `'`). Rust: `integration.rs` `SCRIPT_VERSION = 3` (+ `.script-version`, header check test; files are rewritten when content differs), `shell.rs` `LaunchInput.{exe_dir,data_dir}` → env `KEKENIK_DATA_DIR`.
**B — startup** `startupMode: 'clean'|'restore'` (default clean; settings v3 migrates `restoreSession` true→restore, false→clean). `bootstrap.ts`: settings → profiles → `takeInitialOpenRequest` → (restore only) load workspace → `decideStartupWorkspace` → create tabs; clean overwrites the stored workspace immediately (`saveWorkspaceNow`) and never restores scrollback. Selecting the option flushes settings at once (the 300 ms debounce could be lost on a quick close). Palette: “Toggle: restore previous session on startup”.
**Spurious 2nd PTY (exe folder)**: statically only an *explicit cwd* can reach that spawn (`take_initial_open_request` / open-request; leaf.cwd was never filled by `pty_cwd`). Hypothesis: a launcher/shortcut passing the exe folder or `.` as folder argument. Fixes: `args::build_open_request` (absolute paths only; exe folder never; process cwd never), the first-launch request is now part of the startup decision (no extra tab after a default one), Rust `resolve_cwd_detailed` rejects relative paths and never returns the exe folder. New log lines: `startup: kind=… tabs=…`, `spawn … origin=… cwd_source=…`, `exit … closed-by-app`. **Please read the next spawn.log**: if a second PTY still appears, `origin=` tells which code path created it.
**C — directories** `terminal/cwd.ts` (parse/normalize/translate), per-pane `paneShell.{cwd,cwdKind,cwdDistro}`, mirrored into `Leaf.cwd` (`onPaneCwd`, also names tabs when the shell sets no title: `tabTitleFromCwd`). `actions.newTab(profile?, cwd?, {origin,directory})` (explicit cwd wins), `duplicateTab(ws,id,cwdOf)`, `controller.split` use live cwd. Settings: `newTabDirectory` inherit|profile|home, `showCwdInStatusBar`, `tabTitleFromCwd`. Commands: “New tab in profile start directory” (Ctrl+Shift+Alt+T), “Copy current directory” (Ctrl+Shift+Alt+C); status-bar chip (`.sb-cwd`, home → `~`, middle ellipsis, `<bdi>`). Shell emitters: ps1 (9;9), bash (OSC 7 + Git Bash 9;9 via `pwd -W`, WSL host = distro), cmd PROMPT (unchanged), mock shells (Windows paths for pwsh/cmd/gitbash, `file://Ubuntu/…` for WSL).
**PTY size** `createTerminal.fittedSize()` (first real fit; hidden panes use the last fitted size; 400 ms fallback) awaited in `TerminalView.startSession`. Restarted shells resume in the pane's last cwd.
**Rust (UNVERIFIED)**: `args.rs` (`build_open_request` + 2 tests), `shell.rs` (`resolve_cwd_detailed`, `nearest_existing_dir`, WSL `--cd` Linux paths, `Launch.cwd_source`, 4 tests), `pty.rs` (`SpawnSpec.{origin,cwd_source}`, closed-by-app), `integration.rs`, `commands/pty.rs` (SpawnArgs.origin/cwd_source, `{cwd}` channel message, `log_startup`), `lib.rs` (exe_dir, `move` single-instance closure, command registered).

## Key decisions & conventions
- Never override/proxy a command. Helpers in the global scope are `__kekenik_*`/`Invoke-KekenikProfileLoad` and are removed after use.
- A sanitized profile copy changes `$PSCommandPath`/`$PSScriptRoot` for that one profile (only when it imports the WinGet module).
- WSL: Windows paths go to `wsl.exe --cd` unchanged (documented wsl behaviour); Linux paths are not validated by Rust.
- `docs/BACKEND_CONTRACT.md` stays append-only.

## Commands
`npm run dev|typecheck|build|build:desktop` · `npx tsx scripts/selfcheck.ts` · `npx tsx scripts/smoke-cwd.ts` · `DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1 pwsh -NoProfile -File shell-integration/tests/test-profile-load.ps1` · `cd src-tauri && cargo test -p kekenik-core`.

## Known issues
- Rust never compiled (see above). CI (`--locked`) needs no new crates.
- `pty_cwd` still returns null (PEB reading skipped: struct layouts unverifiable here). Without OSC reports (user replaced the prompt, `-NoProfile`) new tabs fall back to the profile directory.
- oh-my-posh reads `$?` itself; the wrapper can only pre-set `$LASTEXITCODE` (tested with a fake oh-my-posh-style prompt, not with the real binary).
- WSL source → cmd / Git Bash target falls back to home with a toast.
- No browser here: status-bar chip styling is reviewed by reasoning only.

## CARRY-OVER (priority order)
1. Compile + `cargo test -p kekenik-core` (new tests: args, shell cwd/WSL/data dir, integration version). Run on Windows: read `KekenikData\logs\spawn.log` (`startup:` / `origin=` / `cwd_source=`), verify start-up produces ONE pty in clean mode, and the WinGet-profile scenario with real PowerShell 7 and 5.1.
2. Optional `pty_cwd` via `NtQueryInformationProcess` + PEB (windows-sys) once it can be compiled.
3. Stage 08 items: confirmClose for native close, MRU tab switching, RTL paragraph overlay, Windows visual QA.

## Instructions for next stage
Unzip gives a top-level `kekenik-terminal/` folder (the Fix 01 zip was flat). Run `npm ci`. If `startupMode` is renamed again, bump `SETTINGS_VERSION` and add a migration (see `MIGRATIONS[2]`). Bump `SCRIPT_VERSION` + the `kekenik-script-version` headers whenever a shell script changes.
