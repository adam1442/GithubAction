import type { IBufferCell, IBufferLine, IDisposable, ITheme, Terminal } from '@xterm/xterm';
import { hex6, rgba } from '../theme/color';
import { ANSI_KEYS, hasRtl, isLtrLetter, isRtlChar, mapDigits, paragraphDir, rgbToCss, xtermPalette, type DigitMode, type ParagraphMode } from './rtl';

export interface RtlOptions {
  enabled: boolean;
  /** Also shape the row that holds the cursor (the input line). */
  shapeInput: boolean;
  paragraph: ParagraphMode;
  /** Keep the overlay on in the alternate screen (vim, htop, tmux). Off by default: those layouts rely on the grid. */
  altScreen: boolean;
  digits: DigitMode;
  /** CSS font stack: Latin monospace first, then the Persian face, then symbol fallbacks. */
  fontStack: string;
  drawBoldBright: boolean;
}

interface Run { text: string; fgm: number; fg: number; bgm: number; bg: number; flags: number }
interface RowState { el: HTMLDivElement; key: string; nodes: Text[]; text: string; dir: 'rtl' | 'ltr'; offs: number[] }

const BOLD = 1, ITALIC = 2, UNDERLINE = 4, DIM = 8, INVERSE = 16, HIDDEN = 32, STRIKE = 64, SELECTED = 128;

/**
 * RTL Row Overlay. xterm paints a code-point grid with no Arabic shaping and no bidi, so rows that contain
 * right-to-left letters are re-drawn as real DOM text on top of the canvas: the browser then shapes the letters
 * and runs the Unicode Bidirectional Algorithm. Work happens only inside xterm's own render event (output,
 * scroll, resize, cursor move) — there is no timer and no perpetual rAF.
 * Pointer events pass through, selection stays logical (grid based) and is mirrored onto the overlay spans.
 */
export class RtlOverlay {
  onActive: ((active: boolean) => void) | null = null;
  private readonly layer = document.createElement('div');
  private readonly caret = document.createElement('div');
  private readonly screen: HTMLElement;
  private readonly rows = new Map<number, RowState>();
  private readonly offs: IDisposable[] = [];
  private cell: IBufferCell | null = null;
  private opts: RtlOptions;
  private epoch = 0;
  private raf = 0;
  private pendingFull = false;
  private cursorHidden = false;
  private active = false;
  private disposed = false;

  constructor(private readonly term: Terminal, opts: RtlOptions) {
    this.opts = opts;
    this.screen = (term.element?.querySelector('.xterm-screen') as HTMLElement | null) ?? (term.element as HTMLElement);
    this.layer.className = 'rtl-layer';
    this.layer.setAttribute('aria-hidden', 'true');
    this.caret.className = 'rtl-caret';
    this.layer.append(this.caret);
    this.screen.append(this.layer);

    const ta = term.textarea;
    const focus = (on: boolean) => () => this.layer.classList.toggle('is-focused', on);
    const onFocus = focus(true);
    const onBlur = focus(false);
    ta?.addEventListener('focus', onFocus);
    ta?.addEventListener('blur', onBlur);
    this.layer.classList.toggle('is-focused', document.activeElement === ta);
    this.offs.push(
      { dispose: () => { ta?.removeEventListener('focus', onFocus); ta?.removeEventListener('blur', onBlur); } },
      term.onRender(({ start, end }) => this.process(start, end)),
      term.onSelectionChange(() => this.scheduleSelection()),
      term.buffer.onBufferChange(() => this.scheduleFull()),
      term.onResize(() => this.scheduleFull()),
      term.parser.registerCsiHandler({ prefix: '?', final: 'h' }, (p) => { if (p.includes(25)) { this.cursorHidden = false; this.scheduleSelection(); } return false; }),
      term.parser.registerCsiHandler({ prefix: '?', final: 'l' }, (p) => { if (p.includes(25)) { this.cursorHidden = true; this.scheduleSelection(); } return false; }),
    );
  }

  get rowCount(): number { return this.rows.size; }

  configure(opts: RtlOptions): void {
    this.opts = opts;
    this.layer.style.fontFamily = opts.fontStack;
    this.layer.style.fontFeatureSettings = opts.digits === 'persian' ? '"ss01" 0' : 'normal';
    this.invalidate();
  }

  /** Theme / font / metric change: rebuild every overlay row once. */
  invalidate(): void {
    this.epoch++;
    this.scheduleFull();
  }

  private scheduleFull(): void {
    this.pendingFull = true;
    this.arm();
  }

  private scheduleSelection(): void {
    this.arm();
  }

  private arm(): void {
    if (this.raf || this.disposed) return;
    this.raf = requestAnimationFrame(() => {
      this.raf = 0;
      const full = this.pendingFull;
      this.pendingFull = false;
      if (full) this.process(0, this.term.rows - 1);
      else this.processExisting();
    });
  }

  private processExisting(): void {
    if (!this.rows.size) { this.updateCaret(); return; }
    const ys = [...this.rows.keys()].sort((a, b) => a - b);
    this.process(ys[0], ys[ys.length - 1], true);
  }

  private theme(): ITheme { return this.term.options.theme ?? {}; }

  /** Never lets an overlay bug break xterm's render loop: on failure the overlay switches itself off and the raw grid shows. */
  private process(start: number, end: number, existingOnly = false): void {
    if (this.disposed) return;
    try {
      this.run(start, end, existingOnly);
    } catch {
      this.opts = { ...this.opts, enabled: false };
      this.clearAll();
    }
  }

  private run(start: number, end: number, existingOnly: boolean): void {
    const { term, opts } = this;
    const buf = term.buffer.active;
    if (!opts.enabled || (buf.type === 'alternate' && !opts.altScreen)) { this.clearAll(); return; }
    const rect = this.screen.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const cw = rect.width / term.cols;
    const ch = rect.height / term.rows;
    this.cell ??= buf.getNullCell();
    const ls = this.layer.style;
    ls.fontSize = `${term.options.fontSize ?? 14}px`;
    ls.fontWeight = String(term.options.fontWeight ?? 'normal');
    ls.setProperty('--rtl-bold', String(term.options.fontWeightBold ?? 'bold'));
    const sel = term.getSelectionPosition();
    const cursorRow = buf.baseY + buf.cursorY - buf.viewportY;
    const last = Math.min(term.rows - 1, end);
    for (let y = Math.max(0, start); y <= last; y++) {
      if (existingOnly && !this.rows.has(y)) continue;
      this.processRow(y, buf.getLine(buf.viewportY + y), buf.viewportY + y, cw, ch, y === cursorRow, sel);
    }
    this.updateCaret();
    const on = this.rows.size > 0;
    if (on !== this.active) { this.active = on; this.onActive?.(on); }
  }

  private processRow(y: number, line: IBufferLine | undefined, absY: number, cw: number, ch: number, isCursorRow: boolean, sel: ReturnType<Terminal['getSelectionPosition']>): void {
    if (!line) { this.removeRow(y); return; }
    const { term, opts } = this;
    if (!hasRtl(line.translateToString(false)) || (isCursorRow && !opts.shapeInput)) { this.removeRow(y); return; }

    let selFrom = 0;
    let selTo = 0;
    if (sel && absY >= sel.start.y && absY <= sel.end.y) {
      selFrom = absY === sel.start.y ? sel.start.x : 0;
      selTo = absY === sel.end.y ? sel.end.x : term.cols;
    }
    const offs: number[] = new Array<number>(term.cols + 1);
    const runs = this.buildRuns(line, term.cols, selFrom, selTo, offs);
    const cursorOff = isCursorRow ? offs[Math.min(term.buffer.active.cursorX, term.cols)] : 0;
    this.trim(runs, isCursorRow ? cursorOff : 0);
    let raw = '';
    for (const r of runs) raw += r.text;
    const dir = paragraphDir(raw, opts.paragraph);
    const text = mapDigits(raw, opts.digits);

    const key = `${this.epoch}|${term.options.fontSize}|${term.options.fontWeight}|${dir}|${ch.toFixed(2)}|${cw.toFixed(2)}|${runs.map((r) => `${r.fgm},${r.fg},${r.bgm},${r.bg},${r.flags}:${r.text}`).join('\u0001')}`;
    let row = this.rows.get(y);
    if (row && row.key === key) { row.offs = offs; return; }
    if (!row) {
      const el = document.createElement('div');
      el.className = 'rtl-row';
      this.layer.insertBefore(el, this.caret);
      row = { el, key: '', nodes: [], text: '', dir, offs };
      this.rows.set(y, row);
    }
    const th = this.theme();
    const solid = hex6(th.background ?? '', '#000000');
    row.el.style.cssText = `top:${y * ch}px;height:${ch}px;line-height:${ch}px;background:${solid}`;
    row.el.dir = dir;
    row.key = key;
    row.dir = dir;
    row.offs = offs;
    row.text = text;
    row.nodes = [];
    const frag = document.createDocumentFragment();
    let at = 0;
    for (const r of runs) {
      const t = text.slice(at, at + r.text.length);
      at += r.text.length;
      const css = this.runCss(r, th, solid);
      const node = document.createTextNode(t);
      row.nodes.push(node);
      if (css) {
        const span = document.createElement('span');
        span.style.cssText = css;
        span.append(node);
        frag.append(span);
      } else frag.append(node);
    }
    row.el.replaceChildren(frag);
  }

  private buildRuns(line: IBufferLine, cols: number, selFrom: number, selTo: number, offs: number[]): Run[] {
    const runs: Run[] = [];
    const cell = this.cell as IBufferCell;
    let cur: Run | null = null;
    let len = 0;
    for (let x = 0; x < cols; x++) {
      offs[x] = len;
      const c = line.getCell(x, cell);
      if (!c) continue;
      if (c.getWidth() === 0) continue; // second half of a wide character
      let chars = c.getChars();
      if (chars === '') chars = ' ';
      const flags = (c.isBold() ? BOLD : 0) | (c.isItalic() ? ITALIC : 0) | (c.isUnderline() ? UNDERLINE : 0) | (c.isDim() ? DIM : 0)
        | (c.isInverse() ? INVERSE : 0) | (c.isInvisible() ? HIDDEN : 0) | (c.isStrikethrough() ? STRIKE : 0) | (x >= selFrom && x < selTo ? SELECTED : 0);
      const fgm = c.isFgRGB() ? 2 : c.isFgPalette() ? 1 : 0;
      const bgm = c.isBgRGB() ? 2 : c.isBgPalette() ? 1 : 0;
      const fg = fgm ? c.getFgColor() : 0;
      const bg = bgm ? c.getBgColor() : 0;
      if (cur && cur.fgm === fgm && cur.fg === fg && cur.bgm === bgm && cur.bg === bg && cur.flags === flags) cur.text += chars;
      else { cur = { text: chars, fgm, fg, bgm, bg, flags }; runs.push(cur); }
      len += chars.length;
    }
    offs[cols] = len;
    return runs;
  }

  /** Drops trailing blank cells (default background, not selected) but never cuts before `keep` characters. */
  private trim(runs: Run[], keep: number): void {
    let total = 0;
    for (const r of runs) total += r.text.length;
    while (runs.length && total > keep) {
      const r = runs[runs.length - 1];
      if (r.bgm !== 0 || (r.flags & (INVERSE | SELECTED | UNDERLINE | STRIKE))) break;
      const removable = r.text.length - r.text.replace(/ +$/, '').length;
      const cut = Math.min(removable, total - keep);
      if (cut === 0) break;
      r.text = r.text.slice(0, r.text.length - cut);
      total -= cut;
      if (r.text === '') runs.pop(); else break;
    }
  }

  private resolve(th: ITheme, fgSide: boolean, mode: number, value: number, bold: boolean): string {
    if (mode === 0) return fgSide ? (th.foreground ?? 'currentColor') : (th.background ?? 'transparent');
    if (mode === 2) return rgbToCss(value);
    let i = value;
    if (fgSide && bold && this.opts.drawBoldBright && i < 8) i += 8;
    if (i < 16) return (th[ANSI_KEYS[i]] as string | undefined) ?? xtermPalette(i);
    return th.extendedAnsi?.[i - 16] ?? xtermPalette(i);
  }

  private runCss(r: Run, th: ITheme, solid: string): string {
    const f = r.flags;
    if (!f && !r.fgm && !r.bgm) return '';
    let fg = this.resolve(th, true, r.fgm, r.fg, !!(f & BOLD));
    let bg: string | null = r.bgm === 0 ? null : this.resolve(th, false, r.bgm, r.bg, false);
    if (f & INVERSE) { const t = fg; fg = bg ?? solid; bg = t; }
    if (f & HIDDEN) fg = bg ?? solid;
    if (f & DIM) fg = rgba(fg, 0.55);
    let css = `color:${fg};`;
    if (bg) css += `background-color:${bg};`;
    if (f & SELECTED) {
      const s = th.selectionBackground ?? 'rgba(128,128,255,.35)';
      css += `background-image:linear-gradient(${s},${s});`;
      if (th.selectionForeground) css += `color:${th.selectionForeground};`;
    }
    if (f & BOLD) css += 'font-weight:var(--rtl-bold,700);';
    if (f & ITALIC) css += 'font-style:italic;';
    if (f & (UNDERLINE | STRIKE)) css += `text-decoration:${f & UNDERLINE ? 'underline' : ''} ${f & STRIKE ? 'line-through' : ''};text-underline-offset:2px;`;
    return css;
  }

  private removeRow(y: number): void {
    const row = this.rows.get(y);
    if (!row) return;
    row.el.remove();
    this.rows.delete(y);
  }

  private clearAll(): void {
    for (const row of this.rows.values()) row.el.remove();
    this.rows.clear();
    this.caret.classList.remove('is-on');
    if (this.active) { this.active = false; this.onActive?.(false); }
  }

  /** Overlay caret for the input line: positioned from a DOM Range at the logical offset of the cursor column. */
  private updateCaret(): void {
    const { term } = this;
    const buf = term.buffer.active;
    const y = buf.baseY + buf.cursorY - buf.viewportY;
    const row = this.rows.get(y);
    if (!row || this.cursorHidden || y < 0 || y >= term.rows) { this.caret.classList.remove('is-on'); return; }
    const off = Math.min(row.offs[Math.min(buf.cursorX, term.cols)] ?? 0, row.text.length);
    const pos = this.caretPosition(row, off);
    if (!pos) { this.removeRow(y); this.caret.classList.remove('is-on'); return; } // mapping failed: show the raw grid row instead
    const layer = this.layer.getBoundingClientRect();
    const rowTop = row.el.offsetTop;
    const style = term.options.cursorStyle ?? 'bar';
    const s = this.caret.style;
    s.transform = `translate(${pos.x - layer.left}px, ${rowTop}px)`;
    s.height = style === 'underline' ? '2px' : `${row.el.offsetHeight}px`;
    s.marginTop = style === 'underline' ? `${row.el.offsetHeight - 2}px` : '0';
    s.width = style === 'bar' ? '2px' : `${Math.max(pos.w, 2)}px`;
    s.opacity = style === 'block' ? '0.55' : '1';
    s.background = term.options.theme?.cursor ?? 'currentColor';
    this.caret.classList.add('is-on');
  }

  private caretPosition(row: RowState, off: number): { x: number; w: number } | null {
    const len = row.text.length;
    const probe = (at: number): { rect: DOMRect; ch: string } | null => {
      let acc = 0;
      for (const node of row.nodes) {
        const n = node.data.length;
        if (at < acc + n) {
          const i = at - acc;
          const code = node.data.charCodeAt(i);
          const width = code >= 0xd800 && code <= 0xdbff ? 2 : 1;
          const range = document.createRange();
          range.setStart(node, i);
          range.setEnd(node, Math.min(n, i + width));
          const rects = range.getClientRects();
          const rect = rects[0];
          return rect && rect.height > 0 ? { rect, ch: node.data.slice(i, i + width) } : null;
        }
        acc += n;
      }
      return null;
    };
    const rtlOf = (ch: string): boolean => (isRtlChar(ch) ? true : isLtrLetter(ch) || /[0-9]/.test(ch) ? false : row.dir === 'rtl');
    if (len === 0) {
      const r = row.el.getBoundingClientRect();
      return { x: row.dir === 'rtl' ? r.right : r.left, w: 0 };
    }
    if (off < len) {
      const p = probe(off);
      if (!p) return null;
      return { x: rtlOf(p.ch) ? p.rect.right : p.rect.left, w: p.rect.width };
    }
    const p = probe(len - 1);
    if (!p) return null;
    return { x: rtlOf(p.ch) ? p.rect.left : p.rect.right, w: p.rect.width };
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    if (this.raf) cancelAnimationFrame(this.raf);
    for (const d of this.offs) d.dispose();
    this.layer.remove();
    this.rows.clear();
  }
}
