# HANDOFF

## Status
**Fix 03 complete** (on top of Fix 02 / Fix 01 / Stage 07): commands no longer freeze while the window is unfocused / covered / minimised; full audit in `docs/AUDIT_FIX03.md`.
Verified here: `tsc --noEmit`, `vite build` (web + `--mode desktop`), `npx tsx scripts/selfcheck.ts` (25 groups; new: output pump with frozen rAF/timers, 20 MB, ack accounting; Fix 03 settings keys).
**No Rust toolchain here → everything Rust is UNVERIFIED (never compiled).** Crate APIs were checked against the crate sources (tauri 2.13.1, tauri-runtime 2.13.1, wry 0.58.2, tauri-runtime-wry 2.14.0 from static.crates.io): `WebviewWindowBuilder::additional_browser_args(&str)` (REPLACES wry's default `--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`, merged in `host::browser_args`), `WebviewWindow::{request_user_attention(Option<UserAttentionType>), set_overlay_icon(Option<Image>) [cfg windows], set_progress_bar(ProgressBarState{status,progress}), is_focused, is_minimized}`, `Image::new_owned(Vec<u8>,u32,u32)`, `Monitor::work_area() -> &PhysicalRect<i32,u32>`.

## What exists (Fix 03)
**Layer 1 — Rust (`crates/kekenik-core/src/flow.rs`, `pty.rs`)**: `FlowController` (Active / Background / Stalled; `limit` 128 KB, cap 64 MB default / 512 max via `backgroundBufferMB`, stall after 1500 ms without ack **only while a thread is blocked**, `Condvar::wait_timeout` only then). Reader: `wait_ready → read → OscScanner → push`; pump thread: `next_chunk(64 KB, coalesce)`. Ordered, lossless resume. `OscScanner` = streaming ESC]133;C / D[;code] detector (BEL or ST, any split). `pty.rs`: `Pty::spawn_with(spec, sink, hook)`, `CommandEvent`, `RunState`, `run_state()/flow_stats()/set_ui_visible()/resume()/busy_within()`, `PtyManager::{set_window_visible,set_frontend_visible,running_count,any_busy}`; `Pty::resize` ignores cols<2/rows<1.
`host.rs` (browser args, badge dot RGBA, work-area clamp), `applog.rs` (`logs/app.log`, 256 KB cap).
**App crate**: `attention.rs` (events `command-started/finished`, taskbar flash via `request_user_attention(Informational)`, overlay dot green/red, optional indeterminate progress; cleared on focus), `commands/pty.rs` (`pty_set_ui_state`, `pty_resume`, `pty_state`, `log_frontend`), `commands/window.rs` (`win_close_force`, `close_prompt_ack`), `lib.rs` (window events drive visibility; `additional_browser_args`; panic hook → app.log; confirm-close with 2 s guard thread; low-memory gated; restored frame clamped to the work area).
**Frontend**: `terminal/outputPump.ts` (pure, microtask only, hidden ack-on-receipt ≤ 16 MB), `terminal/flowStats.ts` (+ palette “Show PTY flow stats”, `__kekenikDebug.flow()`), `TerminalView` (`sendSize` resize guard, `syncBackend` on show/focus, `onBackendCommand`, title sanitising, OSC 8 handler), `backend/tauri.ts` (microtask ack, `resume/state/onCommand`, close/ui-state/log hooks), `ui/ConfirmClose.tsx`, tab ✓/✗ badge (`flags[tab].done`, `.tab-done` in `styles/fix03.css`), settings (below), OSC 52 provider (write only if `osc52Write`, ≤ 100 KB, never read), 4 KB paste slices with a MessageChannel yield.
**Mock/preview**: `npmsim` (8 MB, spinner, flow-controlled, no timers) and `?simulateHidden=1` (rAF no-op, timers parked, `onVisibilityChange(false)`, replay on thaw; prints how much was deferred).
**Settings (flat keys)**: `keepRenderingActiveInBackground` (true, restart), `backgroundBufferMB` (64), `longCommandSeconds` (10), `notifyLongCommands` (true), `taskbarProgress` (false), `osc52Write` (false). UI: Settings → General (notifications, OSC 52) and → Advanced (WebView2 flags + buffer).

## Key decisions & conventions
- The data path never touches rAF / idle / timers / focus. Anything visual that wants a timer must stay out of `outputPump.ts`, `tauri.ts` ack/data code.
- Rust is authoritative for visibility (window events); the page can only hide, never show. `Focused(true)` always flushes.
- `Exit` stays ordered behind queued data (a shell that exits while the window is hidden shows its exit when you return).
- Contract stays append-only (`docs/BACKEND_CONTRACT.md` → “Fix 03”). A WebView2 flag change needs a restart.

## Commands
`npm run dev|typecheck|build|build:desktop` · `npx tsx scripts/selfcheck.ts` · `cd src-tauri && cargo test -p kekenik-core` (CI runs it) · preview demo: `index.html?simulateHidden=1` then run `npmsim`.

## UNVERIFIED RUST (compile + test first!)
1. `flow.rs` (whole file, incl. 8 tests: 50 MiB no-ack background, 1.5 s stall, ordered flap, cap block/resume, close, scanner splits) · 2. `pty.rs` changes (`spawn_with`, `apply_scan`, reader/pump loops, PtyManager) · 3. `host.rs`, `applog.rs` tests · 4. `attention.rs`, `commands/pty.rs`, `lib.rs` (closure types, `CloseRequested { api, .. }`, `window.emit`, `clamp_to_work_area`) · 5. `Image::new_owned` / `set_overlay_icon` under `cfg(windows)` · 6. Does WebView2 accept the merged args string (single `--disable-features=` list)? Check `chrome://version`-like behaviour via a long run with the window covered.

## Manual test script (Windows)
1. Big project: `npm i` → switch to a *maximised* other app for 10 min → return: the install must be finished (prompt visible, exit code correct), tab shows ✓, taskbar flashed + green dot while away (clears on focus).
2. `ping -t localhost` (counter): minimise 2 min, restore: the counter continues past where it was (no gap in sequence numbers), palette → “Show PTY flow stats”: `mode` back to `active`, `queued 0`.
3. Minimise during `npm i`, restore after 30 s; repeat with Win+D. Check `logs\spawn.log` for `flow:` lines (hidden → background queueing / flushing).
4. Run a command, click the window close button: dialog lists the running tab; “Keep running” cancels; “Close and stop” kills the tree.
5. Settings → Advanced: switch “Keep rendering active” off, restart, repeat test 1 (must still finish: layers 1+2 do not need the flags).

## Known issues
- Rust never compiled. Windows 10 visual QA still pending (Stage 08 items: MRU tab switching, RTL paragraph overlay).
- `cmd.exe` has no OSC 133 C, so Rust never reports running/finished for cmd panes (no flash/badge there).

## CARRY-OVER (priority order)
1. Compile + `cargo test -p kekenik-core`; run the manual script above.
2. Not done from the brief: scroll-to-bottom pill, OSC 133 prompt navigation (Ctrl+Up/Down, select/copy last output), per-tab elapsed chip (needs an event-driven tick; avoid timers), native toast, `pty_cwd`.
3. Audit items “not verified” in `docs/AUDIT_FIX03.md` (AltGr, Ctrl+Backspace, Alt+Enter, restart race, RDP/high-contrast, sleep-resume refresh).

## Instructions for next stage
Zip has a top-level `kekenik-terminal/` folder; run `npm ci`. Do not reintroduce rAF/timers into the output/ack path; extend `scripts/selfcheck.ts` pump tests when touching it. Bump `SETTINGS_VERSION` only for renames (new keys just validate to defaults).
