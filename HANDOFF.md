# HANDOFF

## Status
**Fix 01 complete** (on top of Stage 07): (A) PowerShell WinGet-module crash fixed twice over (spawn-path hardening + Compatibility Guard + auto-recovery), (B) no more fake window ring in the desktop build + native-looking rounded corners on Windows 10 and 11.
Verified here: `tsc --noEmit`, `vite build` (web single-file and `--mode desktop`), TS helper tests (node), JSON validity of capabilities. **No Rust toolchain in this sandbox** → all Rust below is UNVERIFIED (APIs grepped against tauri 2.13.1 / tauri-runtime 2.13.1 / portable-pty 0.9.0 sources).

## What exists
Everything from Stage 07 (see docs/ARCHITECTURE.md) plus Fix 01 (ARCHITECTURE → "Fix 01", DESIGN_SYSTEM → "Window chrome", BACKEND_CONTRACT → "Fix 01").
New files: `kekenik-core/src/{winui,spawnlog}.rs`, `src/app/{hostEnv,windowChrome}.ts`, `src/terminal/powershellGuard.ts`, `src/styles/window.css`.

## Fix 01: what changed + UNVERIFIED RUST (files/functions)
**A — spawn path** (`crates/kekenik-core`)
- `shell.rs`: `build_launch` returns additions only; `WT_SESSION` (per-pane UUID), `TERM_PROGRAM(_VERSION)`, `COLORTERM`; `TERM` only for bash/WSL/other (not PowerShell/cmd); `prefer_installed_pwsh` (real `%ProgramFiles%\PowerShell\7` before Store alias / bare name); `strip_verbatim` + UNC skip in `resolve_cwd`; guard args `-NoLogo -NoProfile -NoExit -Command ". ([scriptblock]::Create(…kekenik.ps1))"` + env `KEKENIK_LOAD_PROFILES=1` (`KEKENIK_NO_OSC=1` when integration is off); `resolve_guard`, `random_uuid`, `missing_required_env`, `is_app_private_env`. 8 new unit tests.
- `pty.rs`: `Pty::spawn` logs to `spawnlog`, removes `WEBVIEW2_*` from the child env, never clears the env; reader keeps the last 2 KB for 20 s; pump thread writes the exit line (`ExitLog::report`). `winjob.rs`: Job Object only with cargo feature `job-object` (off). Orphans: ConPTY master drop + `kill_all` (taskkill /T /F, then TerminateProcess) on `CloseRequested` and `RunEvent::Exit`.
- `spawnlog.rs` (new): `<data>/logs/spawn.log`, 1 MB + one rotated copy, names of env vars only. `winui.rs` (new): `plan()` (Win10/Win11 strategy), `env_script()`, `clamp_launch_size()`, `windows_build()` (registry), `apply_native_frame()` (own `extern "system"` binding to `DwmSetWindowAttribute`, corner pref 33 + border colour none) — UNVERIFIED on Windows.
- `profiles.rs`: `ProfileDef.guard_override`.
- App crate: `commands/pty.rs::spawn_pty` (guard resolution, installs scripts when only the guard needs them, session id, diagnostics), `commands/window.rs::{set_corner_style, apply_native_frame}`, `commands/system.rs::open_data_path`, `lib.rs::{create_main_window, fit_to_work_area}` (`shadow(plan.shadow)`, `initialization_script`, size clamp to work area), `state.rs::chrome`, `capabilities/default.json` (adds `internal-toggle-maximize` — the one the drag-region double-click really uses —, minimize, maximize, unmaximize, close, is-maximized).
- `shell-integration/kekenik.ps1`: guard section (temporary global `Import-Module` proxy using `@args` + `-Global`, loads the 4 `$PROFILE` files, removes the proxy) before the unchanged OSC wrapper.
**A — frontend**: `terminal/powershellGuard.ts` (tail, crash signature, `exitLine`, `newSessionId`), `TerminalView` (`recoverFromWinGetCrash`, in-pane `.guard-card`, one respawn, styled "Session ended" line), settings `guardWinGetCommandNotFound` (Terminal), `diagnosticsLog` + "Open log folder" (Advanced), `profile.guardOverride` persisted via `saveProfile`.
**B — window**: `index.html` inline host script + `app/hostEnv.ts`; chrome.css simulated window only under `[data-host='web']`; `styles/window.css` (desktop: transparent html/body/#root, `.window` fixed edge-to-edge, `--window-radius` 10px on Win10 only, `.window::after` 1 px border, `#root` clip-path, `--win-gap:0`); `windowChrome.ts` (data-maximized/focused/fullscreen/corners + `setCornerStyle`); setting `cornerStyle` (Appearance); resize zones 6 px / 12 px corners. Dev emulation: `?host=desktop&os=win10|win11` (Mock backend, close button inert, status badge hidden).

## Key decisions & conventions
- Guard dot-sources kekenik.ps1 via `[scriptblock]::Create(ReadAllText)` (not `. 'file.ps1'`) so Restricted execution policy cannot block it. Profile files themselves are still subject to the policy exactly as in a normal start.
- Win11: DWM border colour disabled, the page draws the border; radius 0. Win10: no native shadow (rectangular DWM shadow around a transparent window looks wrong) unless `square`.
- Rust reads `guardWinGetCommandNotFound`, `diagnosticsLog`, `cornerStyle` from settings.json (plus the Stage 07 keys). `background_color` stays fully transparent (opacity setting + Acrylic need it; the window is hidden until `app_ready`).
- Data dir, single-instance, flow control, exit-on-channel: unchanged (Stage 07).

## Commands
`npm run dev` · `typecheck` · `build` (web preview) · `build:desktop` · `tauri:build` · `cd src-tauri && cargo test -p kekenik-core` (Linux ok; add `cargo check -p kekenik-core --tests --target x86_64-pc-windows-msvc` if the target is installed). Never `cargo check` the full Tauri crate in a 2 GB box.

## If PowerShell still crashes: how to read KekenikData\logs\spawn.log
Settings → Advanced → "Open log folder". Each start writes: `launch profile=… guard=true|false` · `spawn exe=… args=[…] cwd=… conpty=CxR job_object=false` · `env names (N): …` (+ `env NOT inherited: …` if the parent lacks a required name) · `started pid=…` · `exit pid=… code=-532462766 (0xE0434352) after N ms` · for a shell that dies within 20 s: `process ended within 20 s — last output:` (indented). Checklist: (1) `guard=false`? → setting Off or profile has `-NoProfile`/`-Command` args. (2) `exe=` points into `WindowsApps` → alias used, install the MSI. (3) `env NOT inherited` lists names → start Kekenik from Explorer instead of a stripped launcher. (4) crash text still mentions `WinGet` with `guard=true` → the module is loaded by something other than a plain `Import-Module` (e.g. `Microsoft.PowerShell.Core\Import-Module`, `using module`, a script run via `-File`); add `-NoProfile` to the profile args and load the profile manually. (5) Try `--features job-object` is NOT a fix; it is only for orphan protection.

## Known issues
- Native close (Alt+F4 / taskbar) still ignores `confirmClose` (Stage 07 carry-over). `pty_cwd` returns `null`.
- Guard limitation: an `Import-Module A, Microsoft.WinGet.CommandNotFound` call skips the whole call; fully qualified `Microsoft.PowerShell.Core\Import-Module` bypasses the proxy.
- No browser in the sandbox: window.css (radius, border, clip-path, emulation) is reviewed by reasoning, not by screenshot.

## CARRY-OVER (priority order)
1. Stage 08: CI compile errors of the app crate; run the exe on Windows: spawn each profile, check spawn.log, guard on/off with the WinGet module imported in `$PROFILE`.
2. Windows visual QA: Win10 corners (anti-aliasing, resize zones at rounded corners, Aero Snap, maximize ↔ restore flash), Win11 DWM rounding + CSS border corner pixels, DPR 125/150 %.
3. `confirmClose` for native close requests; Acrylic drag lag on Win10; MRU tab switching; RTL paragraph overlay.

## Instructions for next stage
Keep `docs/BACKEND_CONTRACT.md` append-only. After touching `Cargo.toml` regenerate `Cargo.lock` (CI uses `--locked`); Fix 01 added only a cargo *feature*, no crates. If Win11 shows a double border, remove `DWMWA_BORDER_COLOR` handling in `winui::apply_native_frame`. The zip has a top-level `kekenik-terminal/` folder.
