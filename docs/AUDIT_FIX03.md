# AUDIT — Fix 03 (background freeze)

## Root cause (verified by code reading)
Old data path: `pty.onData → OutputPump.push → requestAnimationFrame` (window "visible") **or** `setTimeout(0)` (hidden) `→ term.write(cb) → pty.ack → setTimeout(0) → invoke('pty_ack')`.
xterm itself schedules its parser with `setTimeout`. A hidden / occluded / minimised WebView2 page gets no rAF at all and timers at 1/s (1/min after ~5 min, "intensive throttling").
Rust (`FlowGate`) paused the console reader whenever `read − acked > 128 KB`, with no escape. → Ack rate ≈ 128 KB per throttled tick, then nothing → ConPTY fills → `npm` blocks in `WriteFile` forever, no OSC 133 D → the spinner stays. Also: `window.onVisibilityChange(false)` on minimise flipped the pump to timers; the pump's rAF branch still deadlocked for *occluded-but-"visible"* windows. Fixed on four layers (below).

## Grep audit: `requestAnimationFrame|requestIdleCallback|setTimeout|setInterval|visibilitychange|hasFocus|blur|IntersectionObserver|ResizeObserver|ack(`
| Use | Verdict |
|---|---|
| `terminal/outputPump.ts` rAF / setTimeout (old) | **CRITICAL PATH — removed**; microtask merge only |
| `backend/tauri.ts` ack `setTimeout(0)` (old) | **CRITICAL PATH — removed**; acks merged per microtask |
| `backend/tauri.ts` kill() `setTimeout(1500)` race | UI only (tab close), harmless when throttled (waits ≤ 1 s longer) |
| xterm `WriteBuffer` `setTimeout` (library) | critical but not ours → hidden panes ack on receipt (cap 16 MB) + Rust background queue |
| `app/visibility.ts`, `onVisibility` | UI only; no data-path branch left (TerminalView.onAppVisible only does repaint/RTL/highlighter/backend sync) |
| `terminal/createTerminal.ts` ResizeObserver → rAF `fitNow` | UI only; PTY resize is guarded (`TerminalView.sendSize`) |
| `terminal/semanticHighlighter.ts` rAF + `isAppVisible()` | UI only (skipped while hidden, one pass on show) |
| `terminal/rtlOverlay.ts` rAF | UI only (rAF pauses by itself) |
| `terminal/bigText.ts` `yieldToMain` `setTimeout(0)` | paste path (user-initiated) — **fixed**: MessageChannel hop, 4 KB slices |
| `app/persistence.ts`, `settings.ts`, `profiles.ts` timers, `visibilitychange` flush | UI/persistence only |
| `app/windowChrome.ts` focus/blur | UI only (title bar dimming) |
| `app/desktop.ts` rAF/timeouts in `signalReady` | startup only |
| `app/debug*.ts` wrappers | dev tooling |
| `ui/**` rAF / timers / ResizeObserver | UI only |
| Rust: `Condvar` in `pty.rs` (old FlowGate) | **CRITICAL PATH — replaced** by `flow.rs` |
| Rust: `notify_visibility` + `lowmem::set_low` | **fixed**: lowers only when no PTY is busy (running or output ≤ 10 s) |

## Findings
| # | Sev | Where | Finding | Status |
|---|---|---|---|---|
| 1 | High | old `outputPump.ts:55`, `tauri.ts:149` | Output/ack path driven by rAF + timers (see above) | **Fixed** — `OutputPump` (microtask), ack per microtask |
| 2 | High | old `pty.rs` `FlowGate::wait_ready` | Reader blocked forever when the UI does not ack | **Fixed** — `kekenik-core/src/flow.rs` (Active / Background / Stalled, 64 MB cap, ordered lossless resume) |
| 3 | High | xterm write callbacks while hidden | Parser callbacks come 1×/s → acks starve | **Fixed** — ack on receipt while hidden (bounded by 16 MB), Rust queues while the window is hidden |
| 4 | High | `createTerminal.ts` `new ClipboardAddon()` | Default provider answers OSC 52 *read* requests (clipboard exfiltration) | **Fixed** — read always empty, write only with `osc52Write`, ≤ 100 KB |
| 5 | High | `lib.rs` `CloseRequested` | Native close killed running shells without asking (setting `confirmClose` was web-only) | **Fixed** — `close-requested` event → confirm dialog listing running tabs; 2 s guard so a hung page cannot make the window unclosable |
| 6 | Med | `TerminalView` resize | PTY resize sent from hidden / 0-size panes | **Fixed** — `sendSize` guard, `pty.resize` and Rust reject cols<2 / rows<1 / NaN; last valid size re-sent on show |
| 7 | Med | `lowmem.rs` | Memory trim could act while a command runs | **Fixed** — gated on `PtyManager::any_busy(10 s)`, normal level restored on show |
| 8 | Med | `lib.rs` window restore | Saved size not clamped to the work area (resolution/DPI/taskbar change) | **Fixed** — `host::clamp_to_area` (unit-tested) |
| 9 | Med | titles | Program-supplied titles unsanitised | **Fixed** — `cleanTitle` (control + bidi-override chars, 120 chars) |
| 10 | Med | OSC 8 links | xterm default activation (`window.open`) | **Fixed** — `linkHandler`: http(s)/file open directly, other schemes ask first |
| 11 | Med | paste | 16 KB slices + throttled `setTimeout` yield | **Fixed** — 4 KB slices, MessageChannel yield |
| 12 | Med | crashes | No Rust/JS crash log | **Fixed** — panic hook + `window.onerror` → `KekenikData/logs/app.log` (256 KB cap) |
| 13 | Med | exit while hidden | `Exit` event is queued behind the background buffer (shell exit shows when the window returns) | Documented, by design (ordering) |
| 14 | Low | `pty_cwd` | still `null` | Known, OSC 7 / 9;9 cover it |
| 15 | Low | taskbar toasts | no native toast (unpackaged exe has no AppUserModelID) | by design: flash + badge + in-app toast |

Verified by reading, no change needed: Ctrl+C with selection (`smartCtrlC`), IME composition guard (`handleKey`), bracketed paste, single-instance second launch (`unminimize/show/set_focus`), DPI change handler (`matchMedia resolution`), spawn error card, "Clear scrollback" and "Restart shell" commands, `strip_verbatim` for `\\?\` paths, UTF-8/ESC splits (bytes go straight to xterm, no per-chunk decoding).
NOT verified / not done (budget): AltGr/dead keys on real layouts, Ctrl+Backspace / Alt+Enter, restart-Enter race, many-tabs-closing-at-once, scrollback per profile, RDP / high-contrast / auto-hide taskbar, sleep-resume UI refresh, scroll-to-bottom pill, prompt navigation (Ctrl+Up/Down), per-tab elapsed chip → CARRY-OVER.
