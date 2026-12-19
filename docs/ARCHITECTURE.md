# Architecture

```
src/
  main.ts            CSS imports + bootstrap (dev: loads app/debug.ts idle-cost counters)
  app/               bootstrap (wiring) · store (pub/sub + AppState) · commands (registry) · appCommands (every action)
                     keybindings · actions (user-level tab/pane operations) · controller (WorkspaceController)
                     profiles (detected+custom, overrides, order, default) · settings · persistence · ui (menu/modal store)
                     palette (colour data) · debugStats (__kekenikDebug.stats / stressTabs) · debug (dev-only idle counters)
  layout/            paneTree (pure tree ops) · workspace (Tab/Workspace reducers + (de)serialisation)
                     TabView (renders one tab: LeafView, splitters, drag & drop) · labels
  backend/           types.ts = contract · index.ts = runtime selection · tauri.ts = typed stub · storage.ts
    mock/            mockBackend, mockPty, mockWindow, fakeShell, prompt, fakeFs, fakeGit, ansi, commands/*
  terminal/          createTerminal (xterm + addons, WebGL on demand) · TerminalView (PTY wiring) · lifecycle (Bag, counters, WebGL pool)
  theme/             themes, applyTheme
  ui/                Preact chrome: App, Titlebar, TabStrip, StatusBar, Menu(+menus.ts builders), Modal(+Host), ShortcutsModal,
                     ProfilesModal, ProfileEditor, reorder (pointer FLIP helper), icons, Toasts, hooks
  styles/            fonts, tokens, base, chrome, terminal, tabs (strip + panes), overlays (menus/modals/forms)
scripts/             selfcheck.ts (pane-tree + workspace checks, `npx tsx scripts/selfcheck.ts`), smoke.mjs (jsdom runtime smoke)
```

## Pane tree (decision: binary tree)
`Node = Leaf{id,profileId,cwd?,title?} | Split{id,dir:'row'|'col',ratio,a,b}`. `row` = side by side (split right), `col` = stacked.
`ratio` is the share of `a`, clamped to 0.05–0.95. Everything in `layout/paneTree.ts` is pure and structurally shared.
Spatial `neighbor()` works on computed unit rectangles (nearest edge, largest overlap wins). `Tab` and `Workspace` live in `layout/workspace.ts`
together with the reducers; reducers return the *same* object when nothing changed so the store never notifies for no-ops.

## Rendering model
```
appStore.workspace ──▶ WorkspaceController.sync() ──▶ TabView.update(tab, visible) ──▶ LeafView (header · terminal body · veil)
```
* One `TabView` per **visited** tab (restored tabs are created lazily on first activation — cheap startup with 10+ tabs).
* Leaves and splitters are **absolutely positioned with percentages** computed from the tree. Re-layout (split/close/move/zoom) never re-parents a
  terminal and never re-renders it; xterm only sees a `ResizeObserver` → rAF → `fit()`.
* Splitter drag: pointer capture, one rAF per move, layout is previewed locally (`applyLayout(resize(root))`) and committed to the store once on release.
* Pane drag (grip): hit-test in unit space → centre = swap, near an edge = `move()` (re-split); drop preview overlay.
* Focus dimming is a CSS veil (`.leaf-veil`, opacity transition) + an accent glow (`.leaf::after`) — no terminal repaint.

## Terminal lifecycle & resources
* Each leaf = 1 xterm + 1 PTY. `TerminalView.setVisible(v)` → `createTerminal.setVisible(v)`: visible panes acquire a WebGL renderer from `webglPool`
  (cap **8**; the rest use the DOM renderer), hidden panes dispose it (xterm keeps the buffer). Hidden tabs are `display:none`.
* Output while hidden raises a single `activity` flag per hidden period (no timers); `bell` likewise. Flags clear when the tab becomes active.
* Disposal: every listener/observer/xterm disposable goes through a `Bag`; `TerminalView.dispose()` → PTY kill, bag, `bundle.dispose()` (RO, DPR/font
  listeners, WebGL, `term.dispose()`). `window.__kekenikDebug.stats()` reports `{terminals, listeners, ptys, observers, webglContexts, tabs, tabViews, panes, domPanes}`;
  `__kekenikDebug.stressTabs(50)` opens/closes 50 tabs and returns before/after stats (must be equal).

## Data flow (unchanged from Stage 01)
```
keyboard → xterm.onData → TerminalView.onInput → PtyHandle.write → (Mock: FakeShell.input | Tauri: ConPTY)
PtyHandle.onData(bytes) → term.write(bytes, cb) → cb → PtyHandle.ack(n)   (flow control)
ResizeObserver → rAF (one-shot) → FitAddon.fit → term.onResize → PtyHandle.resize + controller.size()
```
Keys: xterm's custom key handler and the global capturing `keydown` both consult `matchCommand()` (`app/keybindings.ts`). The global handler ignores events
inside `.xterm`, while a menu/modal is open, and plain typing inside text inputs.

## Persistence
Keys (via `backend.storage`, Mock prefix `kekenik.`): `workspace`, `profiles`, `settings` (+ `workspace.corrupt` / `profiles.corrupt` backups).
Save is debounced 500 ms and armed only by store changes; flushed on `pagehide`/`visibilitychange`. Optional scrollback (500 lines, `addon-serialize`) is stored
inside `workspace` when `settings.restoreScrollback` is on. Corrupt JSON → backup + toast + fresh start.

## Swapping the backend (Stage 07)
See `BACKEND_CONTRACT.md`. Nothing in the UI changed: implement `Backend` in `src/backend/tauri.ts`; honour `SpawnOptions.profile` and `cwd`.

## Stage 03 — themes, settings, highlighter
- **Settings**: `app/settingsSchema.ts` (typed `Settings`, `defaultSettings`, `FIELDS` validators, `migrateSettings` v1→v2, `validateSettings`, `hydrateTheme`) · `app/settings.ts` (`settings.get/set/subscribe`, `updateSettings`, `replaceSettings`, `resetSettings`, 300 ms debounced persist + flush on `pagehide`). Settings live in `appStore.settings`; every consumer subscribes (no restart needed).
- **Themes**: `theme/themes.ts` (16 built-ins; chrome tokens are *derived* from the hand-tuned terminal palette by `deriveUi`), `theme/color.ts` (colour maths), `theme/applyTheme.ts` (`toXtermTheme`, `applyChrome` = the only writer of colour CSS variables), `theme/themeStore.ts` (`allThemes`, `themeFor(profile)`, transient `previewTheme`), `theme/runtime.ts` (`installRuntime`: settings → CSS vars + `html[data-fx|density|round|tabbar|blur]`, effects Auto resolution via media/battery/visibility events), `theme/wtScheme.ts` (Windows Terminal import/export).
- **Per-pane wiring**: `TerminalView` subscribes itself to settings + theme changes (`applySettings`, `refreshTheme`); profile theme override = `themeFor(profile)`; per-profile font size stays in `TabView`.
- **Highlighter**: `terminal/highlightRules.ts` (pure: `scanText`, `highlightPalette`) + `terminal/semanticHighlighter.ts` (xterm markers + decorations, one rAF, alt-screen aware). See PERF_BUDGET.
- **UI chunks**: `ui/lazy.tsx` (`lazyComponent`), `ui/settings/*` (SettingsView, defs = searchable rows, controls, ColorPicker, Popover stack, ThemesPanel, KeybindingsPanel, AdvancedPanel, AboutPanel), `ui/CommandPalette.tsx`, `ui/Onboarding.tsx`. `ui/PasteConfirm.tsx` is static (tiny).
- **Keybindings**: user overrides in `settings.keybindings` (`id → string[]`); `shortcutsFor(cmd)` is the single resolver (matcher, shortcuts overlay, palette, menus).
- **Modals** (`ModalState`): `settings{section?}`, `palette{mode?}`, `onboarding`, `pasteConfirm`. Nested popovers register on a stack (`settings/Popover.tsx`) so Esc closes the popover before the dialog.

## Stage 04 — mouse, clipboard, Persian/RTL, find, links, palette
- **terminal/**: `rtl.ts` (pure bidi/digit/colour helpers) · `rtlOverlay.ts` (RTL Row Overlay, see `PERSIAN.md`) · `links.ts` (`findLinks` pure + `registerLinkProvider` / `linkAtPoint`; wrapped logical lines, UTF-16 → cell map) · `findBar.ts` (vanilla DOM glass bar over the search addon decorations) · `clipboard.ts` (`sanitizePaste`, `lineCount`, `trimTrailingSpaces`) · `termStatus.ts` (store mirrored by the status bar: `rtl`, `mouse`, `alt` of the focused pane).
- `TerminalView` owns per pane: overlay, find bar, link tooltip, copy chip, mouse/clipboard policy (`contextMenu`, `copySelection`, `pasteText`, middle-click, smart Ctrl+C/V). `WebLinksAddon` was replaced by the custom `ILinkProvider`.
- **Right-click** (`rightClick`: `copy-paste` | `menu` | `paste`): in app-mouse mode a plain right-click belongs to the app; with a selection it still copies; `Shift` = bypass (paste / menu).
- **Palette** (`ui/CommandPalette.tsx`): prefix modes `>` `@` `#` `%` `?` `:` parsed from the input; `fuzzy()` returns indices for `<mark>` highlighting; recents persisted through `backend.storage` key `palette.recent`; `:` builds the settings rows lazily from `ui/settings/defs.tsx`; chunk warmed once via `requestIdleCallback` in `bootstrap`. `Command.hidden` keeps a command out of the palette.
- New commands: `terminal.selectAll`, `terminal.reset`, `find.open` (Ctrl+Shift+F), `find.openCtrlF` (Ctrl+F, hidden, only when `ctrlFFind` and the pane is not in the alternate screen), `find.next/prev` (F3 / Shift+F3), `find.searchSelection`, `rtl.cycle` (Ctrl+Alt+R), `rtl.toggle`, `palette.tabs/profiles/settings/help`.


## Stage 05 — Git
- **Pipeline** (all event-driven): `xterm parser (OSC 7/9;9/133)` → `terminal/shellIntegration.ts` (`paneShell` store `{leafId → {cwd,lastExitCode,commandRunning,lastCommandDuration,title}}`, events `onPromptReady` (133;B) / `onCommandFinished` (133;D)) → `git/gitService.ts`.
- **GitService** (`peek/getStatus/refresh/subscribe` + mutating `stage/unstage/commit/checkout`): cwd→root cache, one snapshot per repository root, subscribers per cwd, `setTimeout(0)` burst coalescing, in-flight dedupe (+ one trailing re-run), nothing while `document.hidden` (one refresh on visible), snapshot compared by JSON so unchanged status never re-renders. Triggers are wired in `installGit()`: 133;D, cwd change at prompt, window `focus` (setting), visibility, active tab / focused pane change, manual refresh, any mutation. **No intervals.**
- **UI state**: `git/gitUi.ts` (`open, width, tab, diff, branchAnchor, commitFocus`; width persisted under storage key `git.ui`). Hooks: `git/hooks.ts` (`useGitSnap`, `useActiveCwd`, `useTabShell`). Actions: `git/gitActions.ts` (`typeInTerminal`, commit/checkout wrappers with toasts). Commands: `git/gitCommands.ts`.
- **Components** (`ui/git/`): `GitChrome.tsx` (static, tiny: `GitDock`, `GitOverlays`, `GitSegment`, `TabGit`) lazily loads `GitPanel` (+ `ChangesView`, `HistoryView`), `BranchSwitcher`, `DiffViewer`. Pure modules: `diffModel.ts` (parser, word diff, row builder with folds/gaps, unified + split), `syntax.ts`, `graph.ts` (lane layout), `gitFmt.ts` (relative time, fuzzy, avatars).
- **Dock layout**: `.work-area` = `[pane-host | .gdock]`. The dock gets its width instantly (one terminal refit); only the inner `.gp` slides (transform + opacity, 200 ms). Closing keeps the dock mounted for one 200 ms exit transition (single one-shot timeout).
- **Diff viewer**: fixed row height 20 px; more than 1500 rows → windowed rendering with spacers; hunk jump = `rowIndex × 20`. Folds for ≥ 9 unchanged context lines, gap rows between hunks; "Full file" re-requests with `-U100000`. Lines use `unicode-bidi: plaintext` (Persian/RTL via normal DOM).
- **Mock**: `backend/mock/fakeGit.ts` is a real little repository (file contents HEAD/index/worktree → diffs from `fakeDiff.ts`, 40-commit DAG with 3 merges, branches, remotes, tags, an in-progress merge with one conflict, stash count). The mock shell's `git` command and `backend.git.*` share it, so panel, status bar, tab chip, prompt and `git status` always agree. The fake shell emits OSC 7/9;9/133 like the real integration scripts.

## Stage 06 additions
`terminal/outputPump.ts` (PTY → xterm batching + ack) · `app/visibility.ts` (visibility source of truth + host hook) · `app/perf.ts` (startup marks) · `app/preload.ts` (one-time idle prefetch) ·
`app/errors.ts` + `ui/ErrorBoundary.tsx` (non-fatal error surfaces) · `terminal/bigText.ts` (chunked copy/paste helpers) · `app/debug*.ts` (idle audit, leak test, HUD; debug builds only) · `styles/stage06.css`.
Data path: `pty.onData → OutputPump.push → rAF (or 0 ms timeout while hidden) → term.write(≤64 KB, cb) → cb → pty.ack(n)`.


## Stage 07 — Tauri 2 desktop shell
```
src-tauri/
  Cargo.toml            workspace root = the app crate `kekenik-terminal` (lib `kekenik_terminal_lib`) + member `crates/kekenik-core`
  tauri.conf.json       productName, strict CSP, `app.windows: []` (the window is created in Rust), `bundle.active:false`
  capabilities/default.json   minimal ACL: event listen, start-dragging, toggle-maximize, start-resize-dragging
  .cargo/config.toml    static CRT for x86_64-pc-windows-msvc (read only when cargo runs inside src-tauri/ — Tauri CLI and CI do)
  crates/kekenik-core/  NO tauri dependency, 35 unit tests (run on Linux in the sandbox)
    args.rs       CLI parsing (--cwd, positional dir, --profile, --new-tab, --maximized) + the `C:"` quirk of "%V"
    explorer.rs   HKCU key/command builders (pure) + `registry` (cfg windows, winreg)
    git.rs        git CLI runner (10 s timeout, CREATE_NO_WINDOW) + porcelain-v2 / branch / log parsers
    integration.rs  include_str! of ../../shell-integration/* → written to <data>/shell-integration/ (only when changed)
    profiles.rs   detection (pwsh, powershell, cmd, Git Bash via registry/PATH/common dirs, WSL via UTF-16 `wsl -l -q`)
    shell.rs      profile → program/args/env/cwd incl. integration injection per shell
    pty.rs        portable-pty manager: reader / pump / waiter / writer threads, FlowGate (Mutex+Condvar), coalescing ≤ 4 ms while streaming
    storage.rs    portable data dir, atomic JSON files, `setting*()` peeks into settings.json
    winjob.rs     Job Object (KILL_ON_JOB_CLOSE | SILENT_BREAKAWAY_OK): shells die with the app, GUI apps started from them survive
  src/lib.rs      run(): arg parse → WebView2 check (native MessageBox) → data dir → plugins (single-instance FIRST) → window built in Rust
  src/commands/   pty, profiles, git, window, system, storage (thin wrappers; blocking work runs on the blocking pool)
```
**Data flow (desktop).** `TerminalView → backend.spawn → invoke('pty_spawn', {opts, onEvent: Channel})`. Output bytes: reader thread → pump thread → `Channel.send(InvokeResponseBody::Raw)` → `Channel.onmessage(ArrayBuffer)` → `onData`. The exit notice is `InvokeResponseBody::Json({"exit":code})` on the **same** channel (ordering guarantee). Input: `invoke('pty_write', Uint8Array, {headers:{'x-pty-id'}})`, serialised/coalesced in `tauri.ts` and queued to a writer thread in Rust (never blocks IPC). Acks are summed per tick (`setTimeout 0`) → `pty_ack`.
**Window.** Created hidden, frameless, transparent, shadowed, WebView2 profile in `<data>/WebView2`. `app_ready` (first paint, after rAF) shows it; a 10 s one-shot thread is the safety net. Size/pos/maximized are saved to `window-state.json` on close and restored only if the position is still on a monitor. Visibility (minimised) → `window.onVisibilityChange(bool)` via `eval`; `maximize-change` event on every Resized.
**Frontend desktop-only code:** `backend/tauri.ts`, `app/desktop.ts` (native feel, 8 resize hit-zones → `startResizeDragging`, file drop → `TerminalView.dropPaths`, `open-request` → new tab, Acrylic on `backgroundBlur`, `app_ready`), `terminal/dropPaths.ts` (pure quoting), `ui/settings/ExplorerRow.tsx` (Settings switch + onboarding hint), `styles/desktop.css`.
**Builds.** `npm run build` / `build:web` = single-file web preview with the Mock. `npm run build:desktop` = `vite build --mode desktop` (`.env.desktop` → `VITE_TARGET=tauri`): split chunks, Mock and debug tooling tree-shaken out.


## Fix 01 — spawn path, PowerShell guard, host-aware window
**Spawn path** (`kekenik-core`: `shell.rs` → `pty.rs`). `build_launch` returns *additions only*; `Pty::spawn` starts from `CommandBuilder::new` (= full parent environment, case-insensitive keys) and only removes `WEBVIEW2_*`. No Job Object by default (feature `job-object`, `winjob.rs`): shells are ended by dropping the ConPTY master, `PtyManager::kill_all` on `CloseRequested`/`Exit` (`taskkill /T /F` first, then `TerminateProcess`). `WT_SESSION` = per-pane UUID (frontend `TerminalView.sessionId`); `TERM` only for bash/WSL/unknown. `pwsh` resolves to `%ProgramFiles%\PowerShell\7\pwsh.exe` instead of a bare name / `WindowsApps` alias. cwd = first local existing directory (`\\?\` stripped, UNC skipped except for WSL) → `%USERPROFILE%`.
**Diagnostics** `spawnlog.rs` → `<data>/logs/spawn.log` (1 MB, one rotated copy): launch line, exe/args/cwd/ConPTY size/job flag, env *names* (+ `NOT inherited` list), pid, exit code + uptime, last 2 KB of output when the shell dies within 20 s.
**PowerShell Compatibility Guard.** Setting `guardWinGetCommandNotFound` (auto = on). Active → `pwsh -NoLogo -NoProfile -NoExit -Command ". ([scriptblock]::Create(<kekenik.ps1>))"` + env `KEKENIK_LOAD_PROFILES=1`; `kekenik.ps1` installs a temporary global `Import-Module` proxy (skips `*Microsoft.WinGet.CommandNotFound*`, forwards `@args`, adds `-Global`), dot-sources the four `$PROFILE` files, removes the proxy, then wraps the final `prompt` (OSC 133 / 9;9). `KEKENIK_NO_OSC=1` when shell integration is off. A user-supplied `-NoProfile`/`-Command` disables the guard. Frontend auto-recovery: `terminal/powershellGuard.ts` (4 KB tail, 20 s window, exit code −532462766 / text signature) → card + `profile.guardOverride=true` + exactly one respawn (`TerminalView.recoverFromWinGetCrash`).
**Host-aware window.** `<html data-host=desktop|web data-os=win10|win11|other data-emulated data-maximized data-fullscreen data-focused data-corners>`: set by the inline script in `index.html` (mirrored by `app/hostEnv.ts`), kept current by `app/windowChrome.ts`. Rust defines `window.__KEKENIK_ENV__` (`winui::env_script`, build number from the registry). `?host=desktop&os=win10|win11` emulates the desktop window in a browser. Simulated-window CSS lives under `:root[data-host='web']` in `chrome.css`; everything desktop in `styles/window.css`.
**Corners** (`winui::plan`): Win11 → `decorations(false)`, `shadow(true)`, `DwmSetWindowAttribute(CORNER_PREFERENCE=ROUND, BORDER_COLOR=NONE)`, CSS radius 0 + 1 px CSS border. Win10 → transparent window, `shadow(false)`, CSS radius 10 px (clip on `.window` and `#root` via `clip-path`, border = real 1 px `border` for crisp HiDPI). `square` → radius 0 and native shadow on Win10. Radius is 0 when maximized/fullscreen.

## Fix 02
- **Startup** (`app/startup.ts::decideStartupWorkspace`, pure, unit-tested): `await initSettings → initProfiles → takeInitialOpenRequest → (restore only) restoreWorkspace → decide → create workspace`. `clean` ignores and overwrites the stored workspace/scrollback; `restore` keeps the old behaviour; an open request yields exactly one tab in that directory (clean) or one extra tab (restore).
- **Directories** (`terminal/cwd.ts`, pure): OSC 7 / 9;9 → `{path, kind, distro}` kept per pane in `paneShell`; mirrored into `Leaf.cwd` (restore) by `WorkspaceController.start()` (`onPaneCwd`). `app/spawnCwd.ts::cwdForNewTab` + `resolveSpawnCwd` decide the start directory of new tabs (setting `newTabDirectory`); split and duplicate use the live pane directory. Leaf metadata (origin, cwdSource) is a transient map consumed by the pane's first spawn.
- **PTY size**: `createTerminal.fittedSize()` resolves at the first successful fit (or the window's last fitted size for hidden panes); `TerminalView.startSession` awaits it.
- **PowerShell profiles**: `kekenik.ps1` has no command proxy. `Invoke-KekenikProfileLoad` (dot-sourced, global scope) dot-sources each profile; only profiles mentioning `Microsoft.WinGet.CommandNotFound` are replaced by an AST-sanitized copy in `<data>/cache/profiles/<sha256>.ps1` (UTF-8 BOM). Data dir arrives in `KEKENIK_DATA_DIR`.

## Fix 03 — data path vs. rendering
`ConPTY → reader thread (OscScanner) → FlowController queue → pump thread (≤ 64 KB, ordered) → Channel → OutputPump (microtask) → term.write(cb) → ack → FlowController`. Visibility/focus only change *who may receive*: hidden window ⇒ Rust queues (cap 64 MB) instead of pushing; a silent UI ⇒ Stalled ⇒ same. See docs/AUDIT_FIX03.md and the contract section “Fix 03”.
