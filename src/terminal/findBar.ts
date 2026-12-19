import type { SearchAddon } from '@xterm/addon-search';
import type { IDisposable, Terminal } from '@xterm/xterm';
import { iconSvg } from '../ui/icons';

export interface FindColors { match: string; matchBorder: string; active: string; activeBorder: string; ruler: string }

export interface FindBarOptions {
  term: Terminal;
  search: SearchAddon;
  colors(): FindColors;
  onClose(): void;
}

/** Glass find bar docked to the top-right of a pane. Highlights come from the search addon's decorations. */
export class FindBar {
  readonly el = document.createElement('div');
  private readonly input = document.createElement('input');
  private readonly count = document.createElement('span');
  private readonly toggles = { caseSensitive: false, wholeWord: false, regex: false };
  private readonly sub: IDisposable;
  private readonly toggleEls: Record<keyof FindBar['toggles'], HTMLButtonElement>;
  private opened = false;

  constructor(host: HTMLElement, private readonly o: FindBarOptions) {
    const { el } = this;
    el.className = 'find-bar';
    el.inert = true;
    el.setAttribute('role', 'search');
    this.input.className = 'find-input';
    this.input.placeholder = 'Find in terminal';
    this.input.spellcheck = false;
    this.input.setAttribute('aria-label', 'Find in terminal');
    this.count.className = 'find-count';
    this.count.setAttribute('aria-live', 'polite');

    const mk = (cls: string, label: string, html: string, tip: string, fn: () => void): HTMLButtonElement => {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = cls;
      b.innerHTML = html;
      b.setAttribute('aria-label', label);
      b.dataset.tip = tip;
      b.addEventListener('click', fn);
      b.addEventListener('mousedown', (e) => e.preventDefault());
      return b;
    };
    const tog = (key: keyof FindBar['toggles'], html: string, label: string, tip: string): HTMLButtonElement => {
      const b = mk('find-toggle', label, html, tip, () => {
        this.toggles[key] = !this.toggles[key];
        b.classList.toggle('is-on', this.toggles[key]);
        b.setAttribute('aria-pressed', String(this.toggles[key]));
        this.run('next', true);
      });
      b.setAttribute('aria-pressed', 'false');
      return b;
    };
    this.toggleEls = {
      caseSensitive: tog('caseSensitive', '<span>Aa</span>', 'Match case', 'Match case'),
      wholeWord: tog('wholeWord', '<span class="u">ab</span>', 'Whole word', 'Whole word'),
      regex: tog('regex', '<span>.*</span>', 'Regular expression', 'Regular expression'),
    };
    const prev = mk('find-btn find-prev', 'Previous match', iconSvg('chevronDown', 14, 1.75), 'Previous · Shift+Enter', () => this.run('prev'));
    const next = mk('find-btn', 'Next match', iconSvg('chevronDown', 14, 1.75), 'Next · Enter', () => this.run('next'));
    const close = mk('find-btn', 'Close find bar', iconSvg('x', 14, 1.75), 'Close · Esc', () => this.close());
    const icon = document.createElement('span');
    icon.className = 'find-icon';
    icon.innerHTML = iconSvg('search', 14, 1.75);
    el.append(icon, this.input, this.count, this.toggleEls.caseSensitive, this.toggleEls.wholeWord, this.toggleEls.regex, document.createElement('i'), prev, next, close);
    host.append(el);

    this.input.addEventListener('input', () => this.run('next', true));
    this.input.addEventListener('keydown', (e) => {
      e.stopPropagation();
      if (e.key === 'Escape') { e.preventDefault(); this.close(); }
      else if (e.key === 'Enter' || (e.key === 'F3')) { e.preventDefault(); this.run(e.shiftKey ? 'prev' : 'next'); }
    });
    this.sub = o.search.onDidChangeResults(({ resultIndex, resultCount }) => {
      if (!this.input.value) { this.setCount('', false); return; }
      if (resultCount === 0) this.setCount('No results', true);
      else this.setCount(resultIndex < 0 ? `${resultCount}+` : `${resultIndex + 1} / ${resultCount}`, false);
    });
  }

  get isOpen(): boolean { return this.opened; }

  open(prefill?: string): void {
    if (prefill && !/[\r\n]/.test(prefill)) this.input.value = prefill.slice(0, 200);
    if (!this.opened) {
      this.opened = true;
      this.el.inert = false;
      this.el.classList.add('is-open');
    }
    this.input.focus();
    this.input.select();
    if (this.input.value) this.run('next', true);
  }

  close(): void {
    if (!this.opened) return;
    this.opened = false;
    this.el.classList.remove('is-open');
    this.el.inert = true;
    this.o.search.clearDecorations();
    this.setCount('', false);
    this.o.onClose();
  }

  /** F3 / Shift+F3 without focusing the bar. */
  step(dir: 'next' | 'prev'): void { this.run(dir); }

  private setCount(text: string, empty: boolean): void {
    this.count.textContent = text;
    this.el.classList.toggle('is-empty', empty);
  }

  private run(dir: 'next' | 'prev', incremental = false): void {
    const q = this.input.value;
    if (!q) { this.o.search.clearDecorations(); this.setCount('', false); return; }
    const c = this.o.colors();
    const opts = {
      ...this.toggles,
      incremental,
      decorations: { matchBackground: c.match, matchBorder: c.matchBorder, matchOverviewRuler: c.ruler, activeMatchBackground: c.active, activeMatchBorder: c.activeBorder, activeMatchColorOverviewRuler: c.activeBorder },
    };
    try {
      const found = dir === 'next' ? this.o.search.findNext(q, opts) : this.o.search.findPrevious(q, opts);
      if (!found) this.setCount('No results', true);
    } catch {
      this.setCount('Invalid pattern', true);
    }
  }

  dispose(): void {
    this.sub.dispose();
    this.el.remove();
  }
}
