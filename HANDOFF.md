# HANDOFF

## Status
Stage 07 complete (Tauri 2 packaging, real PTY backend, GitHub Action, Explorer context menu) on top of Stage 06. Next: Stage 08 = fix whatever CI reports for the Rust app crate.
Verified here: `tsc --noEmit`, `vite build` (web single-file **and** `--mode desktop`), selfcheck/check06, workflow + JSON validity, and — on Linux — `cargo test -p kekenik-core` (35 tests incl. a real PTY, flood + flow control, kill, real `git` roundtrip)
and `cargo check -p kekenik-core --tests --target x86_64-pc-windows-msvc` (winreg, Job Object, profile detection compile for Windows). Tauri signatures used by the app crate were grepped against the real crate sources (tauri 2.13.1, plugins, window-vibrancy, webview2-com-sys).

## What exists
- `src-tauri/` workspace: app crate + `crates/kekenik-core` (see docs/ARCHITECTURE.md → Stage 07). `Cargo.lock` is committed (CI uses `--locked`).
- `src/backend/tauri.ts` implements the whole contract; `index.ts` picks it (`VITE_TARGET=tauri` build = Mock tree-shaken; web build = Mock unless `__TAURI_INTERNALS__`).
- `src/app/desktop.ts`: native feel (no context menu / zoom / reload keys in PROD), resize zones, file drop, `open-request` → new tab, Acrylic on Background blur, `app_ready`.
- Settings → General: Shell integration, **Windows Explorer integration** (switch + exe path), Repair Explorer entry; Onboarding offers the Explorer entry once (desktop only).
- `.github/workflows/build-windows-portable.yml`, `scripts/windows/*` (install/uninstall context menu, README-PORTABLE.txt), `docs/RELEASE.md`, icons (`public/favicon.svg` → `src-tauri/icons/*`, `npm run icons`).

## Key decisions & conventions
- Data dir = `<exe folder>\KekenikData` (fallback `%LOCALAPPDATA%\KekenikTerminal`); WebView2 profile inside it; window state in `window-state.json` (manual, no window-state plugin).
- Rust reads only `gitPath`, `shellIntegration`, `explorerAutoRepair` from `settings.json`; the frontend owns the file.
- Exit notice rides the data channel as JSON `{exit}` (ordering). Writes are serialised in JS and queued to a writer thread in Rust.
- Shell injection: PowerShell `-NoExit -Command ". ([scriptblock]::Create([IO.File]::ReadAllText('…')))"` (no execution-policy change needed); cmd via `PROMPT` env var (not `/K`, quoting of `\"` in cmd is unsafe);
  Git Bash `--rcfile kekenik-bashrc.sh -i` + `KEKENIK_LOGIN=1` (a login shell ignores `--rcfile`; the wrapper replays /etc/profile + ~/.bash_profile); WSL via `WSLENV` + `PROMPT_COMMAND` (bash only).
- Job Object adopts only the shell process (`SILENT_BREAKAWAY_OK`) so GUI apps launched from a shell survive the terminal.
- `background_color` is fully transparent on purpose (alpha ≠ 0 is ignored on Win8+/breaks opacity); the window is hidden until `app_ready`.
- Single-instance is the first plugin; second launch → `open-request` event (only when it carries cwd/profile/--new-tab) + restore/focus.
- Explorer menu: HKCU only; `--cwd "%V"`; `C:"` quirk handled in `args::clean_path_arg`.

## Commands
`npm run dev` · `typecheck` · `build` (web preview) · `build:desktop` · `tauri:dev` · `tauri:build` · `icons` · `cd src-tauri && cargo test -p kekenik-core`.
Sandbox note: **never run `cargo check` for the full Tauri crate in a 2 GB box** (the `windows` crate needs > 2 GB and wedges the sandbox); check `-p kekenik-core` only.

## UNVERIFIED RUST (never compiled — target these first in Stage 08)
All of `src-tauri/src/`: `lib.rs` (`run`, `create_main_window`, `on_window_event`, plugin order, `generate_handler!` list), `state.rs`, `native.rs` (MessageBoxW), `lowmem.rs` (feature `webview2-low-memory`, webview2-com 0.39 API),
`commands/{pty,profiles,git,window,system,storage}.rs`, `build.rs`. Likely trouble spots: `#[cfg]` blocks as tail expressions, `Request<'_>` in an async command, `Channel<InvokeResponseBody>` generics, `tauri::webview_version` re-export on `wry`, `window_vibrancy` with `&WebviewWindow`,
capability identifiers (`core:window:allow-start-resize-dragging`), `tauri.conf.json` `"version": "../package.json"`.
Runtime behaviour never seen on Windows: ConPTY exit/EOF ordering (waiter drops the master after `child.wait()`), WebView2 `data_directory`, Job Object assignment, `app_ready` timing while hidden, frameless resize zones, drag-drop positions at DPR ≠ 1, Explorer entries, single-instance forwarding.

## Known issues
- Native close (Alt+F4 / taskbar) does not honour `confirmClose` yet (UI "close" path only).
- `pty_cwd` always returns `null` (OSC tracking in the UI is the source of truth); WSL cwd → git needs `\\wsl$` mapping (not done).
- Web preview is unchanged; real-browser/WebView2 visual QA of Stages 02–07 is still outstanding.

## CARRY-OVER (priority order)
1. Stage 08: fix CI compile errors of the app crate; run the exe on Windows: spawn each profile, resize, flood, Ctrl+C, exit codes.
2. `confirmClose` for native close requests (`CloseRequested` → ask the frontend).
3. Real-browser/WebView2 visual pass (Stages 02–07), DPR 1/1.25/1.5/2, Acrylic on Win10 drag lag.
4. Git polish items from Stage 05/06; MRU tab switching; RTL paragraph overlay (see Stage 06 notes).

## Instructions for next stage
Keep `docs/BACKEND_CONTRACT.md` append-only. If CI reports an error, fix in place; do not restructure the crates. After changing `Cargo.toml` regenerate `Cargo.lock` (`cargo generate-lockfile` inside `src-tauri`) or the workflow's `--locked` will fail.
