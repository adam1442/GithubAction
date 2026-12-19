# Kekenik Terminal

A fast, colourful, ultra-light terminal for Windows 10+ (Tauri 2 shell, xterm.js renderer) with first-class Persian/Arabic support.
This repository currently contains the **web front-end** with a simulated shell (the *Mock backend*); the Rust backend is Stage 07.

## Features
- Tabs, binary-tree split panes (drag to re-dock, zoom, equalize), profiles (PowerShell, CMD, Git Bash, WSL, custom), session restore.
- WebGL renderer (≤ 8 live contexts, DOM fallback and automatic context-loss recovery), truecolor, ligatures, Nerd glyphs, 11 themes + theme editor.
- Persian/Arabic: shaping and RTL overlay, Vazirmatn/Vazir Code, logical-order copy, mixed-direction paragraphs.
- Semantic highlighter, link detection (Ctrl+Click), find bar, command palette, searchable settings, onboarding.
- Git: status bar, branch switcher, Source Control dock, history graph, diff viewer (unified / side-by-side).
- Idle = zero cost: no polling, no perpetual timers or animations; hidden window pauses every optional pass.
- Resilient: error boundaries, in-pane spawn-failure card, WebGL recovery, flow-controlled output (`flood` is safe), chunked large paste/copy.
- Accessible: tab/tabpanel/dialog/menu roles, focus traps and restore, visible focus rings, reduced-motion and high-contrast modes, screen-reader toggle, UI text ≥ 4.5:1 in every theme.

## Shortcuts
| Action | Keys | Action | Keys |
|---|---|---|---|
| Command palette | `Ctrl+Shift+P` | Settings | `Ctrl+,` |
| New tab / close tab | `Ctrl+Shift+T` / `Ctrl+F4` | Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| Split right / down / auto | `Alt+Shift+Plus` / `Alt+Shift+Minus` / `Alt+Shift+D` | Close / zoom pane | `Ctrl+Shift+W` / `Ctrl+Shift+Z` |
| Copy / paste | `Ctrl+Shift+C` / `Ctrl+Shift+V` | Clear scrollback | `Ctrl+Shift+K` |
| Find | `Ctrl+F` / `Ctrl+Shift+F` | Zoom font | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Source Control | `Ctrl+Shift+G` | Switch branch | `Ctrl+Alt+B` |
| Rename tab | `F2` | Maximize | `F11` |
| All shortcuts | `F1` | RTL paragraph mode | `Ctrl+Alt+R` |

## Try it (web preview, simulated shell)
`help`, `neofetch`, `colors`, `persian`, `tui`, `git status`, `flood` (200k lines), `cat bigfile.log`, `cat /dev/urandom` (Ctrl+C stops).
Debug tools: append `?debug=1` → a small **dbg** pill (bottom-left) offers *Idle check*, *Stats*, *Flood probe*, *Leak test*; the same API lives on `window.__kekenikDebug`.

## Develop
```
npm ci
npm run dev            # dev server
npm run typecheck
npm run build          # single-file web preview → dist/index.html
npm run build:split    # multi-chunk build (what Tauri bundles) + node scripts/bundle-report.mjs
```
Tests: `npx tsx scripts/selfcheck.ts check03.ts check05.ts check06.ts contrast.ts`; jsdom smokes need `npm i --no-save jsdom` (see HANDOFF.md).

## Architecture
`src/app` wiring, store, commands, settings, perf/debug · `src/layout` pane tree + tab views · `src/terminal` xterm wrapper, output pump, RTL overlay, highlighter, shell integration ·
`src/backend` contract (`types.ts`), Mock backend, Tauri stub · `src/git` service · `src/ui` Preact chrome (lazy panels) · `src/styles` tokens + CSS.
Details: `docs/ARCHITECTURE.md`, `docs/BACKEND_CONTRACT.md`, `docs/DESIGN_SYSTEM.md`, `docs/PERF_BUDGET.md`, `docs/PERF_REPORT.md`, `docs/PERSIAN.md`.


## Desktop app (Stage 07)
Portable Windows 10/11 x64 build (Tauri 2, WebView2, ConPTY). CI builds it: see [docs/RELEASE.md](docs/RELEASE.md). Local build on Windows:
prerequisites **Rust (MSVC)**, **Node 20**, **WebView2 Runtime**; then `npm ci && npm run tauri:build` → `src-tauri\target\release\kekenik-terminal.exe` (rename to `Kekenik Terminal.exe`).
`npm run tauri:dev` starts the dev window. Scripts: `build` / `build:web` (web preview, Mock backend), `build:desktop` (Tauri frontend, no Mock), `tauri:dev`, `tauri:build`, `icons` (re-render `public/favicon.svg` → all icon sizes).
Rust tests (any OS): `cd src-tauri && cargo test -p kekenik-core`. User docs: [scripts/windows/README-PORTABLE.txt](scripts/windows/README-PORTABLE.txt).
