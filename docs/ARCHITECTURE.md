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


## Stage 07 — native Tauri shell
- `src-tauri/Cargo.toml` is a workspace with the app crate and `crates/kekenik-core`; the core has no Tauri dependency.
- `src/backend/tauri.ts` implements `Backend`; `src/backend/index.ts` selects it for the `tauri` Vite mode or Tauri internals.
  The web target retains `mock/`; desktop tree-shaking removes Mock-only initialization.
- `src-tauri/src/lib.rs` creates `main` in Rust with `app.windows: []`, a portable data directory and a separate WebView2
  data directory. The window starts hidden and `app_ready` shows it after the first painted frame.
- `commands/pty.rs` adapts core callbacks to `Channel<InvokeResponseBody>`; output is `Raw(Vec<u8>)`, input is a raw
  request body with the PTY id in `x-kekenik-pty-id`. The frontend buffers data until `TerminalView` subscribes.
- `commands/git.rs` moves blocking Git CLI work to `spawn_blocking`. `commands/window.rs` owns native window operations;
  `commands/system.rs` owns version/data-dir/Explorer and queued open requests. Single-instance is the first plugin.
- `src/app/native.ts` is loaded only for the Tauri backend. It owns native-only listeners and is disposed with the app.
