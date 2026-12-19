# Persian / Arabic-script support (Stage 04)

## Problem
xterm.js draws a fixed grid, one code point per cell. Its canvas/WebGL renderers neither **shape** Arabic letters (initial / medial / final forms are lost, letters stay disconnected) nor run the **Unicode Bidirectional Algorithm** (RTL runs show in typed order, i.e. reversed). A plain xterm therefore shows broken Persian.

## Solution: RTL Row Overlay (`src/terminal/rtlOverlay.ts`, pure helpers in `rtl.ts`)
Rows that contain a strong RTL letter (`U+0590–08FF, FB1D–FDFF, FE70–FEFF`; digits and lone ZWNJ/ZWJ do **not** trigger it) are re-drawn as real DOM text in a layer inside `.xterm-screen`, above the canvas. The browser shapes and reorders; xterm's grid stays the single source of truth.

| Aspect | Behaviour |
|---|---|
| Trigger | `term.onRender({start,end})` only — output, scroll, resize, cursor move. Selection / cursor-visibility / settings changes arm **one** `requestAnimationFrame`. No timer, no perpetual rAF. Idle = 0 work. |
| Detection | `line.translateToString(false)` + one regex per rendered row. Rows without RTL are removed from the layer. |
| Row DOM | `div.rtl-row` absolutely positioned at `y × cellHeight` (cell size = `.xterm-screen` rect ÷ cols/rows, public API only), opaque theme background → fully masks the canvas text below. `dir="rtl|ltr"` is set explicitly per row. |
| Attribute runs | one `<span>` per run of equal fg / bg / bold / italic / underline / strike / dim / inverse / invisible / selected. Palette 0‑15 → theme colours, 16‑255 → xterm cube, RGB passthrough, `drawBoldBright` honoured. |
| Cache | Row signature = epoch + font metrics + run list; unchanged rows cost one string compare, no DOM writes. `invalidate()` (theme/font/setting change) bumps the epoch. |
| Paragraph direction | `Auto` = first strong letter (UAX #9 P2/P3) · `Force RTL` = rows whose letters are mostly RTL are RTL, others auto · `Force LTR`. RTL rows are right-aligned to the grid's right edge. `Ctrl+Alt+R` cycles; status bar chip "RTL: Auto" shows while the overlay has rows. |
| Digits | `As typed` / `۱۲۳` / `123` — display only, 1:1 UTF-16 length (cursor offsets stay valid), applied to overlay rows only. |
| Input line | xterm's cursor is masked by the overlay row; an overlay caret is positioned from a DOM `Range` at the logical offset of the cursor column (leading edge of the next char; trailing edge of the previous one at end of line). If the Range yields no rect the overlay row is dropped (raw but correct editing). Setting *Shape RTL text on the input line*. Caret is a static bar/block/underline in the theme cursor colour (no blink — idle cost 0). |
| Selection | Stays logical (xterm grid selection). `getSelectionPosition()` is mirrored onto spans (`selectionBackground` overlay gradient). `getSelection()` therefore returns logical-order text incl. ZWNJ. |
| Pointer | `pointer-events:none` on the layer; selection, links and mouse reporting reach the grid below. |
| Alternate screen | Overlay off (vim/htop/tmux grids would break). Setting *Shaping in full-screen apps* turns it on. Selection/copy untouched either way. |
| Safety | Any exception inside the overlay disables it and clears the layer (raw grid shows); disposal removes the layer, listeners and rAF. |
| Fallback | Setting *DOM renderer for RTL (legacy)*: xterm switches to its DOM renderer and the overlay is disabled. The browser shapes text inside rows, but bidi order and the grid are not corrected; per-cell letter-spacing breaks joins in some fonts. For troubleshooting only. |

## Fonts
Terminal grid stack: JetBrains Mono → Symbols Nerd Font Mono → **Vazirmatn** → system mono (bundled, no CDN). Overlay stack: Latin monospace → *Persian font* → Nerd symbols. Setting *Persian font*: Vazirmatn (default) · **Vazir Code** (monospace, npm `vazir-code-font`, OFL, `docs/licenses/VazirCode-LICENSE.txt`) · System (Segoe UI / Tahoma / Noto). Letter-spacing is intentionally **not** applied to overlay rows (it breaks Arabic joining).

## Widths
Unicode 11 addon active. Verified against the real xterm in jsdom (`scripts/smoke04.ts`): ZWNJ, ZWJ, harakat U+064B–065F, U+0670 are zero-width and attach to the previous cell; emoji = 2 cells; `می‌خواهم` (7 letters + ZWNJ) advances the cursor 7 cells. The mock shell mirrors this (`cellWidth`) and its backspace / ←→ treat *letter + harakat* as one grapheme (ZWNJ is a normal single character).
Double-click word selection: default `wordSeparators` now also contains `، ؛ ؟ « »`.

## Input / IME
Typing goes through xterm's textarea (`compositionstart/end` handled by xterm), paste is UTF-8 intact and sanitised (C0/C1 controls stripped, ESC included, tab/newline kept). `Alt+Shift` layout switching is left to the OS. **Not verifiable in this sandbox:** real IME composition (no duplicate characters expected: the overlay never touches the textarea).

## Test fixtures (`persian` command, `ls ~` shows `اسناد/`, `cat ~/اسناد/گزارش.txt`)
1 plain · 2 Arabic · 3 mixed (`echo "سلام world ۱۲۳"`, `git commit -m "اولین کامیت"`, `PS C:\> سلام`) · 4 ZWNJ · 5 harakat · 6 SGR colour (+ bold/italic/underline/inverse/dim/strike) · 7 box-drawing table · 8 long wrapping line · 9 Persian + emoji · 10 Persian file names / path link · 11 git log.

## Test matrix
Legend: ✔ automated in jsdom with the real xterm (`scripts/smoke04.ts`, `scripts/smoke04ui.mjs`) · ◐ logic verified, **pixels unverified** (no browser in the build sandbox) · ✖ known limitation.

| Case | Result |
|---|---|
| Strong-RTL detection (Latin, Persian, Arabic+harakat, digits-only) | ✔ |
| Paragraph direction auto / force-RTL / force-LTR, prompt `PS C:\> سلام` = LTR, indented Persian = RTL | ✔ |
| Overlay creates rows only for RTL rows, logical text order kept, ZWNJ kept | ✔ |
| SGR colour spans, selection mirrored onto spans, selection text logical | ✔ |
| Alt screen: overlay off, returns after leaving | ✔ |
| Wheel in alt screen without mouse mode → arrow keys (xterm default) | ✔ |
| Overlay + status chip + `Ctrl+Alt+R` inside the real app | ✔ |
| Overlay pass for 50 RTL rows: cold 27–32 ms in jsdom (DOM creation is ~10× slower than Chrome), cached 1–3 ms | ◐ budget < 2 ms must be re-measured in WebView2 |
| Joined letters / bidi order actually rendered | ◐ browser feature, expected correct |
| Overlay caret placement from `Range` | ◐ |
| Persian input on the prompt line, backspace on harakat | ✔ (shell logic) / ◐ (rendering) |
| IME composition | ✖ untested |
| Wrapped Persian lines (hard wrap at the grid edge) | ✖ each grid row is shaped separately: a word cut by the wrap loses its join and reading order across rows follows the grid (top→bottom, each row right-aligned in RTL) |
| Box-drawing tables containing Persian | ✖ the grid alignment of `│` is lost on shaped rows (proportional Persian glyphs); text stays readable |
| Search highlights / semantic-highlighter colours on overlay rows | ✖ drawn on the canvas, masked by the overlay (active search match is still the selection, which is mirrored) |
| Link underline on hover inside shaped rows | ✖ the underline is canvas-drawn; click and tooltip still work |
| Row containing wide emoji + Persian | ◐ glyph width follows the font, not 2 cells |
| letter-spacing ≠ 0 | ✖ ignored on overlay rows |
