# Design system — "Midnight Aurora"

Deep blue-black surfaces, quiet glass, crisp 1px hairlines, generous radii, one soft aurora accent (violet → cyan → pink) used sparingly: active-tab underline, logo, primary button, status dot, TUI/gradient text. Static grain (`--grain`) on chrome only.

## Tokens (`src/styles/tokens.css`; colour tokens are overridden at runtime by `applyTheme`)
| group | tokens |
|---|---|
| surfaces | `--bg-0..3`, `--surface`, `--surface-hover`, `--surface-active`, `--glass`, `--border`, `--border-strong` |
| text | `--text-0..3` |
| accent | `--accent`, `--accent-2`, `--accent-3`, `--accent-gradient`, `--accent-soft` |
| status | `--success`, `--warn`, `--danger`, `--info`, `--win-close-hover` |
| terminal | `--term-bg`, `--term-fg`, `--term-pad` |
| radii | `--r-1..4` = 6 / 10 / 14 / 20 px |
| spacing | `--s-1..8` (4 px base) |
| shadows | `--shadow-sm/md/lg/glow` |
| motion | `--t-fast 120ms`, `--t-med 180ms`, `--t-slow 220ms`, `--ease-out`, `--ease-spring` |
| type | `--font-ui` (Inter Variable 13px), `--font-term` (JetBrains Mono Variable → Symbols Nerd Font Mono → Vazirmatn) |
| layout | `--titlebar-h 36px`, `--statusbar-h 26px`, `--win-gap 28px` |
| focus | `--ring` (2px inner + 2px accent-2 outer) used by `:focus-visible` |

Rule: components use tokens only. Hex values live in `tokens.css` and `theme/themes.ts` (data).

## Theme model (`theme/themes.ts`)
`Theme { id, name, type, terminal{background,foreground,cursor,cursorAccent,selectionBackground,ansi[16]}, ui{…tokens}, gradient[3] }`. `applyTheme(theme)` writes CSS variables; `toXtermTheme(theme)` yields the xterm `ITheme`. Default: **Kekenik Midnight**.

## Components
- **Window** (14px radius, `--shadow-lg`, desktop backdrop with static radial aurora blobs). Maximized → full-bleed, square.
- **Titlebar 36px**: logo mark, tab strip (`.tab`, `.tab.is-active` with gradient underline), new-tab icon button, drag spacer, Windows-10 style controls (46px wide, close hover `#e81123`).
- **Status bar 26px**: profile (icon + name) · centre slot `data-slot="git"` (Stage 05) · `cols×rows`, `UTF-8`, preview badge.
- **Toasts**: glass, bottom-right, spring-in 220ms, auto-dismiss, `once` keys.
- **Tooltips**: CSS-only via `data-tip`, 500ms delay.
- **Icons**: `src/ui/icons.ts`, Lucide-style 24px grid, 1.5px stroke (1px for window controls). No emoji in chrome.

## Motion rules
Only in response to input; 120–220ms; `--ease-out` for movement, `--ease-spring` for pop/press. No infinite animations, no rAF loops. `prefers-reduced-motion` collapses all durations.

## Terminal surface
Pane = theme background, 12px padding (left/top/bottom), inner top hairline, thin rounded scrollbar thumb that turns cyan on hover. Cursor: 2px bar, pink (`#ff7ac6`).

## Stage 02 additions
* **Tab strip** (`styles/tabs.css`): 28px pill tabs; a single `.tab-indicator` (pill + 2px underline) slides between tabs with `transform`/`width` transitions
  (snapped without transition when sizes change via ResizeObserver). Tab colour tag = 2px gradient underline (`--tab-tag`), activity = glowing dot, bell = warn icon,
  pane count chip. Add/close = 160 ms flex-basis/opacity keyframes (closed tabs live on as "ghosts" until the animation ends).
* **Panes**: no gaps; 1px splitter line inside a 4px hit area that glows `--accent-2` on hover/drag; focused pane = accent inset glow, unfocused = veil
  (`--pane-dim` = 1 − `settings.unfocusedOpacity`, default 0.18). Hover pill (grip · split right/down · zoom · close) appears after 260 ms; `showPaneTitles` turns it into a 24px bar.
* **Menus** (`.menu`): glass, 8px radius items, keycaps right-aligned, spring entry 170 ms. **Modals** (`.modal`): scale .98→1 + fade, focus trap, Esc/backdrop close.
* **Keycaps** `kbd`, **switch**, **swatch**, **chips**, **badge**, `btn-ghost`/`btn-primary.is-sm`, `.input` live in `overlays.css`.
* Colour *data* for user-pickable tags lives in `app/palette.ts` (8 swatches) — the only place besides tokens/themes/Mock palette that holds hex values.

## Stage 03 additions
- **Themes**: 16 built-ins (Kekenik Midnight/Aurora/Dawn, Catppuccin Mocha/Latte, Tokyo Night/Storm, Dracula, Nord, Gruvbox Dark, Rosé Pine, One Dark, Solarized Dark, Everforest, Kanagawa, Synthwave '84). Foreground ≥ 7:1, ANSI ≥ 3:1 (black/bright-black excepted) — verified by `scripts/contrast.ts`. Accent = `{from, via?, to}` → `--accent`, `--accent-2`, `--accent-3`, `--accent-gradient`.
- **Effects levels** (`html[data-fx]`): *full* glass blur + grain + glows; *balanced* 8 px blur, no grain, soft glow; *minimal* solid surfaces (`--glass` = `--bg-2`), single-colour accent, `backdrop-filter: none`, transitions/animations ≈ 0 (visual bell stays). *auto* = minimal on reduced-motion / battery < 20 % / hidden window.
- **Controls** (`styles/settings.css`): `k-switch`, `k-slider` (filled gradient track), `k-stepper`, `k-seg` (sliding thumb), `k-select` + `k-pop` popover (portalled to `<body>`, 140 ms fade+translate), `k-swatch`/picker, `kbd` keycaps. Rows: `.srow` (title, description, optional note, control).
- Grain: `--grain` tile at `opacity .035; mix-blend-mode: overlay` on `.modal/.menu/.k-pop/.toast` (full only) and the titlebar/statusbar.
- Density (`data-density=compact`), rounded corners off (`data-round=off` shrinks `--r-*`), tab bar auto-hide (`data-tabbar=auto` + `data-single-tab`).

## Stage 04 additions (`styles/stage04.css`)
- **Find bar**: 38 px glass pill, top-right of the pane, spring-in 180 ms (opacity + translateY, `visibility` delayed on close so it never traps focus; `inert` when closed). Toggles `Aa` / `ab` / `.*` use the accent-soft pressed state. Empty result = danger-coloured input + count.
- **Link tooltip / copy chip**: small glass chips (`--glass`, `--r-1`); the chip animates once (900 ms, in 100 ms) and removes itself on `animationend`.
- **Palette**: mode pill (accent-soft) in the input, `<mark>` match highlight in `--accent-2`, group headings (Recent / category), mode keycaps in the footer.
- **RTL layer**: no tokens of its own — colours come from the xterm theme; caret uses the theme cursor colour.
- Status bar chips: `RTL: Auto|Force RTL|LTR` (button, cycles) and `Mouse: app` (tooltip: hold Shift to select).


## Git surfaces (Stage 05)
Colour language: **clean** `--success`, **dirty / modified** `--warn`, **conflict / deleted** `--danger`, **untracked / remote** `--info`, **ahead** `--accent-2`, **behind** `--accent-3`, HEAD pill = `--accent-gradient`.
Status letters M/A/D/R/U/! are 16 px tinted badges. Branch graph lanes cycle `--accent, --accent-2, --accent-3, --success, --warn, --info`. Diff add/del rows are 11 % tints, word highlights 34 %.
Motion: dock 200 ms slide, switcher/diff 140–180 ms pop, spinner only while a command runs, refresh icon spins only while refreshing. All gated by `prefers-reduced-motion`.


## Window chrome (Fix 01)
| Token | Value |
|---|---|
| `--window-radius` | `10px` on Windows 10 (desktop, not square/maximized/fullscreen), otherwise `0px` (Windows 11: DWM rounds natively). Never animated. |
| `--window-border` | `var(--border-strong)` focused, `var(--border)` when the window is unfocused. Drawn as a 1 px `border` on `.window::after` (crisp at 125 % / 150 %). |
| `--win-gap` | `28px` in the web preview, `0px` on desktop. |
Rules: the simulated window (inset, shadow, radius, closed screen, "Web Preview" badge) exists only for `data-host="web"`. On desktop `html, body, #root` are transparent, margin 0, `overflow:hidden`; `.window` is `position:fixed; inset:0`. The clipping container is `.window` (`overflow:hidden; isolation:isolate`) plus `clip-path` on `#root` so dialogs, menus and toasts also follow the radius. Resize hit zones are 6 px (12 px corners). Setting: Appearance → Window corners (Auto / Rounded / Square).
