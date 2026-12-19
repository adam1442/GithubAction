# HANDOFF

## Status (stage reached, date)
Stage 07 complete in the Linux sandbox — Tauri 2 packaging, real Rust command surface, portable data directory,
Explorer integration, single-instance forwarding and Windows CI. Date: 2026-12-19. Live preview: https://4173-i9d890x3k07kpss4mor94.e2b.app/. Tool calls used: 67/75 at handoff writing.
Verified here: TypeScript strict typecheck; web and desktop Vite builds; Mock-marker tree-shaking check; workflow YAML parse;
10 kekenik-core unit tests; root Cargo.lock generation; Tauri icon generation. No Windows/WebView2 runtime is available.

## What exists (feature list, file map highlights)
- `src/backend/tauri.ts`: complete typed contract adapter; raw `ArrayBuffer` PTY channels, ordered raw writes with
  `x-kekenik-pty-id` header, acknowledgements, Git, storage, clipboard, window and system events.
- `src/backend/index.ts` + Vite `mode=tauri`: native selection and Mock tree-shaking; web build retains Mock.
- `src/app/native.ts`: native defaults suppression, resize hit zones, dropped paths, visibility and window effects.
- `src-tauri/crates/kekenik-core`: args, profiles, PTY manager with 128 KiB Condvar flow control, Git CLI/parsers,
  portable atomic storage, Explorer registry builders and unit tests.
- `src-tauri/src`: Tauri commands, hidden-until-ready frameless window, portable `KekenikData`, WebView2 data directory,
  window state, single-instance `open-request`, close confirmation and visibility events.
- `scripts/windows/*`, `.github/workflows/build-windows-portable.yml`, `docs/RELEASE.md`, generated `src-tauri/icons/`.
- Settings → General: shell integration, Explorer integration/path, one-time Explorer offer. Status bar keeps the
  unobtrusive `Web Preview · simulated shell` badge only for Mock.

## Key decisions & conventions
- Tauri/API/CLI 2.13.x, plugins 2.x, portable-pty 0.9.0; root lockfile is committed. CI uses stable Rust because the
  pinned Tauri 2.13.1 release declares Rust 1.92; sandbox Cargo is 1.85.1.
- Data is `<exe folder>/KekenikData/` with LOCALAPPDATA fallback; WebView2 uses `<data>/WebView2`.
- No timers/polling were added to Rust or the native frontend. PTY readers block on read; acknowledgement resumes them.
- Explorer is HKCU-only. PowerShell scripts locate the exe relative to `$PSScriptRoot`.
- Raw binary writes use Tauri raw request bodies, never base64. Git commands run off the async UI thread with 10 s timeout.

## Commands (dev, build, typecheck)
`npm run typecheck` · `npm run build:web` · `npm run build:desktop` · `npm run tauri:dev` · `npm run tauri:build -- --no-bundle`.
CI: `cargo check --manifest-path src-tauri/Cargo.toml --locked` then `cargo test -p kekenik-core`.
Sandbox core test gotcha: temporarily isolate `src-tauri/Cargo.toml` when offline-checking the core because the root
workspace also resolves the not-yet-cached Tauri app dependencies; restore it immediately.

## Known issues
- Full Tauri/Windows compilation and WebView2 runtime QA are UNVERIFIED here; CI is the verifier.
- `pty_kill` uses portable-pty's child killer, but the requested Windows Job Object `KILL_ON_JOB_CLOSE` tree-kill guard
  is not implemented yet. Orphan-child protection remains a release-blocking CARRY-OVER item.
- The `webview2-low-memory` feature is declared for the workflow input, but the actual `SetMemoryUsageTargetLevel` hook
  is not implemented. PTY reads are sent per blocking read; the optional 4 ms coalescing optimization is not present.
- `getCwd()` deliberately returns `None` (best-effort contract). Opacity is applied to the webview surface, not a Win32
  layered-window call. Acrylic can lag during drag on Windows 10.
- Real-browser visual/idle/WebGL/RTL QA from Stage 06 remains outstanding; no browser is installed in this sandbox.

## CARRY-OVER (unfinished items, ordered by priority)
1. Run Stage 08 CI on Windows; fix any Tauri/API/version errors and verify the produced `Kekenik Terminal.exe` name.
2. Implement Windows Job Object tree-kill/`KILL_ON_JOB_CLOSE` in `kekenik-core` and test orphan shells on shutdown.
3. Implement the optional WebView2 low-memory hint behind `webview2-low-memory`; test minimized/restored transitions.
4. Add PTY read coalescing if profiling shows it is needed; perform WebView2 visual, DPI, flow-control and idle QA.
5. Previous Stage 06 items: real-browser RTL wrapped-line polish, MRU tabs, close-pane-on-exit, Git stash/discard UI.

## Instructions for next stage (gotchas)
UNVERIFIED RUST: all of `src-tauri/src/**` (especially `lib.rs`, `commands/*.rs`, `state.rs`) and all `cfg(windows)`
code in core `profiles.rs`, `explorer.rs`, `pty.rs`; Windows MessageBox and monitor/window-state APIs need CI review.
Do not recreate Stage 06. Preserve raw channels and the backend contract. Rebuild `dist/` as web after any desktop build
for the preview. The source zip intentionally excludes `node_modules`, `dist`, `.git` and Cargo target directories.
