import type { IDecoration, IDisposable, IMarker, Terminal } from '@xterm/xterm';
import type { HighlightSettings } from '../app/settingsSchema';
import { highlightPalette, scanText, type HlPalette } from './highlightRules';
import type { Theme } from '../theme/themes';
import { isAppVisible } from '../app/visibility';

const MAX_DECORATIONS_PER_PASS = 400;
const MAX_LINE_CHARS = 2000;
/** Lines kept decorated beyond the viewport edges (cheap scrolling by one or two lines). */
const MARGIN = 2;

/** `text` = the line text the decorations were computed for ('' = needs (re)work). */
interface Entry { marker: IMarker; text: string; decos: IDecoration[] }

export interface HighlighterConfig { settings: HighlightSettings; theme: Theme; vibrant: boolean }

/**
 * Colours output with xterm decorations (foreground only). Work happens in ONE requestAnimationFrame after
 * output / scroll / resize, only for visible lines whose text changed. Cells the program already coloured are never touched;
 * the alternate screen (TUIs) and lines > 2000 chars are skipped. No timers, no polling: idle cost is zero.
 */
export class SemanticHighlighter {
  private entries: Entry[] = [];
  private palette: HlPalette = {};
  private cfg: HighlighterConfig | null = null;
  private listeners: IDisposable[] = [];
  private raf = 0;
  private visible = false;
  private disposed = false;
  private readonly run = (): void => { this.raf = 0; this.pass(); };

  constructor(private readonly term: Terminal) {}

  configure(cfg: HighlighterConfig): void {
    const prev = this.cfg;
    if (prev && prev.settings === cfg.settings && prev.theme === cfg.theme && prev.vibrant === cfg.vibrant) return; // nothing relevant changed
    const was = prev?.settings.enabled ?? false;
    this.cfg = cfg;
    this.palette = highlightPalette(cfg.theme, cfg.vibrant, cfg.settings);
    this.clear();
    if (cfg.settings.enabled && !was) this.attach();
    else if (!cfg.settings.enabled && was) this.detach();
    this.schedule();
  }

  setVisible(v: boolean): void {
    this.visible = v;
    if (v) this.schedule();
    else if (this.raf) { cancelAnimationFrame(this.raf); this.raf = 0; }
  }

  private attach(): void {
    const t = this.term;
    const go = (): void => this.schedule();
    this.listeners = [t.onWriteParsed(go), t.onScroll(go), t.onResize(go), t.buffer.onBufferChange(go)];
  }

  private detach(): void {
    this.listeners.forEach((l) => l.dispose());
    this.listeners = [];
  }

  private schedule(): void {
    if (this.raf || this.disposed || !this.visible || !isAppVisible() || !this.cfg?.settings.enabled) return;
    this.raf = requestAnimationFrame(this.run);
  }

  private clear(): void {
    for (const e of this.entries) { e.decos.forEach((d) => d.dispose()); e.marker.dispose(); }
    this.entries = [];
  }

  private pass(): void {
    const cfg = this.cfg;
    if (!cfg || !cfg.settings.enabled || this.disposed) return;
    const { term } = this;
    const buf = term.buffer.active;
    if (buf.type === 'alternate') { this.clear(); return; }
    const top = buf.viewportY;
    const rows = term.rows;
    const cols = term.cols;

    // keep one entry per visible line; dispose everything that scrolled away
    const byLine = new Map<number, Entry>();
    const keep: Entry[] = [];
    for (const e of this.entries) {
      const ln = e.marker.line;
      if (e.marker.isDisposed || ln < top - MARGIN || ln > top + rows + MARGIN || byLine.has(ln)) {
        e.decos.forEach((d) => d.dispose());
        e.marker.dispose();
        continue;
      }
      byLine.set(ln, e);
      keep.push(e);
    }
    this.entries = keep;

    const on = cfg.settings.categories;
    const cell = buf.getNullCell();
    const colOf: number[] = [];
    const endOf: number[] = [];
    const styled: number[] = [];
    let budget = MAX_DECORATIONS_PER_PASS;

    for (let r = 0; r < rows; r++) {
      const y = top + r;
      const line = buf.getLine(y);
      if (!line) continue;
      const quick = line.translateToString(true); // native, cheap: unchanged text → nothing to do
      const entry = byLine.get(y);
      if (entry && entry.text === quick) continue;
      if (quick.length === 0 || quick.length > MAX_LINE_CHARS) {
        if (entry) { entry.decos.forEach((d) => d.dispose()); entry.decos = []; entry.text = quick.length ? quick : ''; }
        continue;
      }
      // map UTF-16 indices → terminal columns and note cells the program coloured itself
      colOf.length = 0; endOf.length = 0; styled.length = 0;
      let text = '';
      let nStyled = 0;
      for (let x = 0; x < cols; x++) {
        const c = line.getCell(x, cell);
        if (!c) break;
        const w = c.getWidth();
        if (w === 0) continue;
        const chars = c.getChars() || ' ';
        const st = c.isFgDefault() && !c.isInverse() && !c.isInvisible() ? 0 : 1;
        nStyled += st;
        for (let i = 0; i < chars.length; i++) { colOf.push(x); endOf.push(x + w); styled.push(st); }
        text += chars;
      }
      let len = text.length;
      while (len > 0 && text.charCodeAt(len - 1) === 32) len--;
      let e = entry;
      if (e) { e.decos.forEach((d) => d.dispose()); e.decos = []; }
      else {
        const marker = term.registerMarker(y - (buf.baseY + buf.cursorY));
        if (!marker) continue;
        e = { marker, text: '', decos: [] };
        this.entries.push(e);
        byLine.set(y, e);
      }
      e.text = quick;
      if (len === 0 || nStyled >= len) continue; // blank, or the program coloured everything
      if (budget <= 0) { e.text = ''; continue; } // retried on the next pass
      for (const m of scanText(len < text.length ? text.slice(0, len) : text, on)) {
        let free = true;
        for (let i = m.start; i < m.end; i++) if (styled[i]) { free = false; break; }
        if (!free) continue;
        if (budget <= 0) { e.text = ''; break; }
        const x = colOf[m.start];
        const d = term.registerDecoration({ marker: e.marker, x, width: Math.max(1, endOf[m.end - 1] - x), foregroundColor: this.palette[m.key] ?? this.palette.errors });
        if (d) { e.decos.push(d); budget--; }
      }
    }
  }

  dispose(): void {
    this.disposed = true;
    if (this.raf) cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.detach();
    this.clear();
  }
}
