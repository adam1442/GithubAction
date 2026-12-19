# Performance budget

| metric | target | stage-01 status |
|---|---|---|
| Idle CPU | ≈ 0 % | no app timers/rAF at idle. The only timer is xterm's cursor blink, which stops when the window loses focus. |
| Timers at idle | 0 app-owned | `app/debug.ts` (dev only) counts `setInterval`/rAF/timeouts: `window.__kekenikDebug.report()` |
| Keystroke path | < 8 ms main thread | FakeShell echo = one string write per key; WebGL render by xterm |
| Initial JS (gzip, excl. xterm) | < 300 KB | app + Preact ≈ 60 KB gzip (verify with `npm run build:split`) |
| Web preview `index.html` | n/a | single self-contained file; ~1.5 MB because fonts (≈ 650 KB, mostly the Nerd symbols subset) and xterm are inlined |
| Memory | < 150 MB idle, 1 tab | scrollback 5000 lines |
| Flood | 200k lines without UI freeze | producer paused at 128 KB un-acked (flow control) |

Rules: no polling; resize = ResizeObserver → one rAF; DPR change = one-shot `matchMedia` listener re-armed on change; fonts loaded before `term.open()`.

## Stage 02
* WebGL contexts ≤ 8 (visible panes only); hidden tabs hold none. Tabs restored from disk create no terminal until first shown.
* Splitter drag: ≤ 1 layout pass per frame; commit once on release. No timers/rAF at idle (persistence timer exists only for 500 ms after a change).

## Stage 03
Measured in the sandbox (Node 20, jsdom; no real browser was available — re-measure on WebView2).

| item | budget | measured |
|---|---|---|
| Highlighter rule engine (`scanText`, 16 categories) | < 1 ms / 100 lines (spec) | **0.51 ms / 100 lines** (`npx tsx scripts/hlbench.ts`, warm JIT, ~390 matches per 100 lines) |
| Highlighter full viewport pass (30 rows × 100 cols, reads cells + decorates) | < 6 ms cold | **3–5 ms cold** on a synthetic worst case (~7 spans/row ≈ 200 `registerDecoration` calls, which dominate); **0.12–0.2 ms** when nothing changed (`translateToString` fast-skip). Typical output has 1–3 spans/line. `npx esbuild scripts/hlsmoke.ts … && node scripts/hlrun.mjs` |
| Decorations | ≤ 400 created per pass, only visible lines ± 2 | flood of 2000 lines → ~200 live decorations (viewport-bound) |
| Idle | 0 timers / 0 rAF | highlighter schedules ONE rAF only after `onWriteParsed` / scroll / resize; settings persist = 300 ms debounce after a change; blink-stop = one-shot timeout after a keystroke; effects use `matchMedia`/`visibilitychange`/Battery **events** |
| Initial bundle growth vs Stage 02 (split build, gzip) | ≤ +40 KB | **JS +14.5 KB** (57.6 → 72.1), **CSS +0.7 KB**. Settings (14.7 KB JS + 4.7 KB CSS), palette (1.6 + 0.7 KB) and onboarding (0.9 KB) are lazy chunks, loaded on first open |
| Theme switch | instant, no flicker | one pass of `setProperty` (≈ 40 vars) + `term.options.theme` per pane; no DOM rebuild |

Rules added: no `backdrop-filter` behind the terminal canvas (glass only on popovers/menus/modals/titlebar); Effects = Minimal removes blur, grain, glows and all transitions/animations (`html[data-fx]`).
The single-file preview build inlines lazy chunks into one `index.html` (`inlineDynamicImports`); the code-split numbers above come from `npm run build:split`.

Note: the spec target of < 1 ms / 100 lines is met by the matching engine; end-to-end cost on a cold viewport is higher because xterm's decoration objects are created per span. Hard caps (400/pass, viewport ± 2 lines, 2000 chars/line, no alt-screen) bound the worst case.

## Stage 04
- RTL overlay: work only inside `onRender` (+ one rAF for selection / cursor-visibility). Rows without RTL cost one `translateToString` + one regex. Unchanged shaped rows cost a string compare. jsdom: cold pass 50 RTL rows ≈ 27–32 ms (DOM creation dominated, ~10× slower than Chrome), cached ≈ 1–3 ms. **Re-measure in WebView2 (target < 2 ms).**
- Find bar, link provider (per-text LRU, 200 entries), palette: event-driven. No timers added; the only timer is the one-shot `setTimeout` fallback for palette warm-up when `requestIdleCallback` is missing.


## Git (Stage 05)
- Idle cost: zero timers; `GitService` runs `git status` only on events. One `status` per repository per burst; the result is skipped (no render) when unchanged.
- Cap: `gitMaxFiles` (default 2000) → backend `limit`, UI shows "+N more". Diff viewer windows rows above 1500; history list is windowed (46 px rows).
- Panel chunk is warmed once on idle (`bootstrap`), so the dock opens without a network/parse step. jsdom smoke: panel open → first paint of rows within one task.

## Stage 06 — FINAL budgets (Stage 07 must preserve)
| item | budget | measured (Stage 06) |
|---|---|---|
| Idle: recurring timers / rAF / running animations / RO callbacks | 0 (`__kekenikDebug.assertIdle()` passes with 4 tabs / 6 panes) | 0 violations (jsdom) |
| Cursor blink | stops `cursorBlinkStopSec` (default **10 s**) after the last key/focus | one-shot timer, xterm blink disposed |
| Initial JS (gzip, excl. xterm) | ≤ 120 KB | **≈ 90 KB** (`index-*.js`, split build) |
| xterm vendor chunk (gzip) | ≤ 180 KB | **≈ 133 KB** |
| CSS (gzip) | ≤ 25 KB total, initial ≤ 16 KB | total ≈ 20 KB, initial ≈ 15 KB |
| Lazy chunks | settings, palette, git panel, branch switcher, diff viewer, shortcuts, profiles, profile editor, onboarding | fetched once in idle slices after the first prompt |
| PTY → xterm | ≤ 64 KB per `term.write`, one batch per frame, ack from write callback, backend pause at 128 KB un-acked | `scripts/check06.ts` |
| Fonts | terminal critical path = JetBrains Mono 400/700 + Inter only; Nerd symbols (`unicode-range` PUA) and Vazirmatn load lazily | — |
| First paint | < 300 ms (marks `app-start → fonts-ready → terminal-ready → first-prompt`) | **must be measured on WebView2** (no browser in the Stage 06 sandbox) |
| Memory | < 150 MB idle with 1 tab; flood leaves heap within +10 % | Node heap +1.4 MB after 200k lines (jsdom) |
Rules: no `will-change` outside drags (`tab-ghost`/`rtl-caret` only), `contain: layout paint style` on `.pane` and `.gp`, skeletons only while a lazy chunk loads.


## Fix 03 additions
- Idle cost unchanged: no new timers, no polling. New waits are blocking `Condvar` waits; a *timeout* is used only (a) while a PTY thread is actually blocked on the UI (stall detection, 1.5 s) and (b) for the ≤ 4 ms burst-coalescing window while output streams.
- Memory: ≤ `backgroundBufferMB` (default 64 MB, max 512) per PTY, only while the window is hidden / the UI stalled, released as soon as it is flushed. Frontend side: at most 16 MB of un-parsed bytes per pane while hidden (xterm discards at 50 MB).
- `lowmem` (opt-in cargo feature) never lowers memory while a PTY is busy (running command or output in the last 10 s).
- Output path: 0 rAF, 0 timers; one microtask per burst.
