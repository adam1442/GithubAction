# Performance report — Stage 06

**Honesty note.** The Stage 06 sandbox has no real browser. Everything below marked *jsdom* was measured with Node 20 + jsdom + xterm's DOM renderer
(no GPU, no layout), which is 5–20× slower than Chromium for rendering; those numbers are upper bounds for JS-side cost and cannot validate paint, WebGL or CSS.
Items marked **TO MEASURE** must be checked on WebView2 in Stage 07 using the tools described here.

## 1. Idle-zero audit
`?debug=1` (or dev) loads `app/debug.ts` *before* the app. It wraps `setTimeout/setInterval/requestAnimationFrame`, `addEventListener`, `ResizeObserver` and listens to
`animationstart/transitionrun`. `__kekenikDebug.assertIdle()` first waits out one-shot "stop after inactivity" timers (cursor blink), then observes 3 s and fails on:
live intervals · any rAF/timeout scheduled · running or started animations · ResizeObserver callbacks · user input during the window. Pending one-shots are listed separately.

Result (jsdom, 4 tabs / 6 panes / 6 xterm + 6 PTYs, `cursorBlinkStopSec` = 3): **ok = true**, 0 violations, 0 pending one-shots; again after a 200k-line flood: ok.
`stats()` at idle: 0 intervals, 0 pending rAF, 0 animations, 6 xterm, 0 WebGL (DOM renderer in jsdom), 7 ResizeObservers (6 panes + 1 shell), 27 global listeners.
Fixed offenders: cursor blink never stopped by default (default is now 10 s and is re-armed on focus/keystroke/settings change; xterm disposes its blink timer/CSS animation when the option turns off);
first-prompt fallback timer is cleared once the prompt arrives; toasts own and clear their timers (cap 4, click to dismiss); output pump uses rAF only when visible.
Known gap: an application that sets DECSCUSR *blinking* (e.g. `CSI 1 q`) overrides the option inside xterm; blink then lasts until the app resets it.
Hover tooltips are pure CSS (no timers); link tooltip is shown from xterm's link hover events. No `mousemove` listener exists outside pointer-captured drags.

## 2. Throughput & flow control
`PTY → OutputPump (≤ 64 KB / frame) → term.write(chunk, cb) → pty.ack(n)`; backend pauses at 128 KB un-acked. While hidden a 0 ms timeout drains the queue (rAF is paused by browsers).
`scripts/check06.ts`: all writes ≤ 64 KB, bytes/order preserved, ack total = bytes, 5000×100 B packets → 8 writes, `flushNow` synchronous, `dispose` drops pending.
jsdom `flood` probe (200k lines ≈ 15 MB, DOM renderer): completes, UI event loop never stalled > ~130 ms (jsdom), Node heap 62.4 → 63.8 MB after the flood, scrollback trimmed to 5000 + rows lines.
`cat /dev/urandom` (binary noise, ESC/C1 filtered) and `cat bigfile.log` (150k lines) use the same flow control; Ctrl+C stops flood / urandom immediately (shell exit 130).
Large paste: 1 MB paste returns control in < 350 ms (jsdom) and is sent in 16 KB slices (cancel with Ctrl+C); selections > 1 MB are copied through a Blob built from 256 KB slices.
xterm 6 logs every stray DEL (0x7f) as "Parsing error" — `logLevel: 'off'` removes the console flood. **TO MEASURE:** input latency < 50 ms during `flood` in Chromium (use the *Flood probe*: frame-gap p95, loop lag, long tasks).

## 3. Startup & bundle
Marks: `app-start` (first line of `main.ts`) → `fonts-ready` (critical faces loaded) → `terminal-ready` (first PTY spawned) → `first-prompt` (OSC 133 A). Read with `__kekenikDebug.startup()`
(ms since navigation start; also `first-paint`, `first-contentful-paint`). **TO MEASURE** on a mid laptop: target first paint < 300 ms.
Critical path = chrome + one terminal. Terminal critical fonts: JetBrains Mono 400/700 + Inter. Nerd symbols (430 KB) now has `unicode-range` (PUA only) and loads when first drawn; Vazirmatn in the background; the atlas / RTL overlay refresh on `loadingdone`.
Lazy chunks (settings, palette, git panel, branch switcher, diff viewer, shortcuts, profiles, profile editor, onboarding) are prefetched once, one per idle slice, after the first prompt (6 s fallback timer for shells without OSC 133).
Skeleton cards (shimmer) exist only while a lazy modal loads and appear after 160 ms.

Split build (`npm run build:split`, gzip level 9 via `scripts/bundle-report.mjs --md`; woff2 fonts omitted):

| file | raw KB | gzip KB |
|---|---:|---:|
| assets/xterm-ep54lxPT.js | 504.9 | 132.9 |
| assets/index-BmYaLCud.js | 240.6 | 89.9 |
| assets/index-Hd2zy4iG.css | 72.3 | 13.9 |
| assets/defs-DI-xu8_c.js | 29.8 | 10.0 |
| assets/SettingsView-CC4DB9Is.js | 20.1 | 7.3 |
| assets/GitPanel-CIZlHCmt.js | 17.2 | 6.0 |
| assets/controls-D94Wu5ae.css | 22.1 | 4.6 |
| assets/DiffViewer-B0G3R6wz.js | 9.7 | 4.0 |
| assets/CommandPalette-0jYxgsvx.js | 7.6 | 3.5 |
| assets/ProfileEditor-C511yVUe.js | 8.3 | 3.2 |
| assets/controls-s-qcCtWU.js | 5.6 | 2.3 |
| assets/debugStats-Dp3Hq8Kp.js | 4.6 | 2.2 |

JS total gzip 272.0 KB · xterm chunk 132.9 KB · JS excl. xterm 139.1 KB · CSS 20.1 KB

Targets: initial JS ≤ 120 KB gzip (excl. xterm) ✔ · xterm ≤ 180 KB ✔ · CSS ≤ 25 KB ✔. Debug chunks (`debug`, `debugStats`, ≈ 4 KB gzip) are separate chunks in the split build and never fetched without `?debug=1`.
The single-file preview inlines everything (≈ 1.9 MB because fonts and xterm are base64 inside `index.html`).

## 4. Leak tests
`__kekenikDebug.leakTest({tabs:100, panels:100, floods:5})` (HUD: *Leak (full)*; console helper `scripts/leaktest.console.js`) opens/closes tabs with a split, settings / palette / git panel, runs `flood`, then diffs `stats()`.
jsdom (15 tabs, 10 panel cycles, 1 flood): xterm +0, PTY +0, WebGL +0, ResizeObserver +0, Bag listeners +0, observers +0, global listeners +0, DOM nodes +41 (toast/skeleton remnants within threshold). `ok = true`.
Disposal covers the race where a tab is closed while its terminal is still initialising. **TO MEASURE:** `performance.memory` and WebGL texture atlases in Chromium (run with `--js-flags=--expose-gc`).

## 5. Remaining risks
- Real-browser paint cost of the RTL overlay and highlighter on 200-column panes (Stage 04 note still applies).
- `contain: paint` on `.pane` / `.gp` is untested visually (no browser): if a glow or tooltip is clipped, relax to `contain: layout style`.
- Per-theme UI contrast is guaranteed at runtime (`readableOn` clamps `--text-2/--text-3` to 4.5:1 on bg1–bg3: 31 of 32 theme tokens needed it); terminal ANSI colours are only checked ≥ 3:1.
- Tauri: IPC chunking for > 1 MB clipboard strings and PTY read pacing are Rust-side responsibilities (see Contract, Stage 06).
