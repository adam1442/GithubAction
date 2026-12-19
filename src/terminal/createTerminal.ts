import { Terminal } from '@xterm/xterm';
import { ClipboardAddon } from '@xterm/addon-clipboard';
import { appStore } from '../app/store';
import { FitAddon } from '@xterm/addon-fit';
import { SearchAddon } from '@xterm/addon-search';
import { SerializeAddon } from '@xterm/addon-serialize';
import { Unicode11Addon } from '@xterm/addon-unicode11';
import { WebglAddon } from '@xterm/addon-webgl';
import type { ITheme } from '@xterm/xterm';
import type { Settings } from '../app/settingsSchema';
import { loadTerminalFonts } from './fonts';
import { termOptionsFrom } from './termOptions';
import { Bag, webglPool } from './lifecycle';
import { markOnce } from '../app/perf';

export interface CreateTerminalOptions {
  fontSize: number;
  theme: ITheme;
  settings: Settings;
  onWebglLost(): void;
}

/** Last size any pane was fitted to: background tabs (not laid out yet) spawn their shell at this size. */
let lastFitted: { cols: number; rows: number } | null = null;
const fitWaiters = new Set<() => void>();

export interface TerminalBundle {
  term: Terminal;
  fit: FitAddon;
  search: SearchAddon;
  serialize: SerializeAddon;
  /** Coalesced, event-driven fit (never perpetual). */
  scheduleFit(): void;
  /** Resolves with the pane's real laid-out size (first successful fit). Hidden panes borrow the window's last fitted size. */
  fittedSize(timeoutMs?: number): Promise<{ cols: number; rows: number }>;
  fitNow(): void;
  hasWebgl(): boolean;
  setRenderer(mode: Settings['renderer']): void;
  /** Visible panes get a WebGL renderer (capped pool); hidden ones release it and keep their buffer. */
  setVisible(visible: boolean): void;
  dispose(): void;
}

export async function createTerminal(container: HTMLElement, o: CreateTerminalOptions): Promise<TerminalBundle> {
  await loadTerminalFonts(o.fontSize);
  markOnce('fonts-ready');

  const bag = new Bag();
  const term = new Terminal({
    allowProposedApi: true,
    logLevel: 'off', // xterm 6 logs every stray DEL (0x7f) as a "Parsing error"; `cat /dev/urandom` would flood the console
    ...termOptionsFrom(o.settings),
    fontSize: o.fontSize,
    customGlyphs: true,
    allowTransparency: true,
    theme: o.theme,
  });
  const fit = new FitAddon();
  const search = new SearchAddon();
  const serialize = new SerializeAddon();
  term.open(container);
  term.loadAddon(fit);
  term.loadAddon(new Unicode11Addon());
  term.unicode.activeVersion = '11';
  term.loadAddon(search);
  term.loadAddon(serialize);
  // OSC 52: programs may only WRITE the clipboard, only when the user allowed it, capped; reading answers with an empty string
  term.loadAddon(new ClipboardAddon(undefined, {
    readText: () => Promise.resolve(''),
    writeText: (_selection, text) => (appStore.get().settings.osc52Write && text.length <= 100_000 ? navigator.clipboard.writeText(text).catch(() => undefined) : Promise.resolve()),
  }));

  let webgl: WebglAddon | null = null;
  let rendererMode: Settings['renderer'] = o.settings.rtlLegacyDom ? 'dom' : o.settings.renderer;
  let shown = false;
  let disposed = false;
  const disposeWebgl = () => {
    if (!webgl) return;
    const addon = webgl;
    webgl = null;
    webglPool.release(term);
    try { addon.dispose(); } catch { /* context already lost */ }
  };
  // context loss: fall back to the DOM renderer at once, then try to re-create the context (max 2×) before giving up
  let lossCount = 0;
  let retryTimer = 0;
  const recover = () => {
    disposeWebgl();
    if (disposed) return;
    term.refresh(0, Math.max(0, term.rows - 1));
    if (lossCount++ < 2 && shown) {
      retryTimer = window.setTimeout(() => {
        retryTimer = 0;
        enableWebgl();
        if (webgl) term.refresh(0, Math.max(0, term.rows - 1)); else o.onWebglLost();
      }, 500);
    } else o.onWebglLost();
  };
  const enableWebgl = () => {
    if (webgl || disposed || rendererMode === 'dom' || !webglPool.acquire(term)) return;
    try {
      const addon = new WebglAddon();
      addon.onContextLoss(recover);
      term.loadAddon(addon);
      webgl = addon;
    } catch {
      webgl = null;
      webglPool.release(term); // no WebGL2 available: the DOM renderer stays active
    }
  };

  let raf = 0;
  let fitted = false;
  const fitNow = () => {
    raf = 0;
    if (disposed || container.offsetWidth === 0 || container.offsetHeight === 0) return; // hidden: keep the last geometry
    try {
      const dims = fit.proposeDimensions();
      // tiny panes keep their last geometry instead of collapsing to a 1-column terminal
      if (dims && dims.cols >= 2 && dims.rows >= 1) {
        fit.fit();
        fitted = true;
        lastFitted = { cols: term.cols, rows: term.rows };
        [...fitWaiters].forEach((w) => w());
      }
    } catch { /* container detached */ }
  };
  const scheduleFit = () => { if (!raf && !disposed) raf = requestAnimationFrame(fitNow); };
  bag.observe(new ResizeObserver(scheduleFit), container);

  const refreshAtlas = () => { webgl?.clearTextureAtlas(); scheduleFit(); };
  let mq: MediaQueryList | null = null;
  const onDpr = () => { refreshAtlas(); arm(); };
  const arm = () => {
    mq = window.matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`);
    mq.addEventListener('change', onDpr, { once: true });
  };
  arm();
  bag.add(() => mq?.removeEventListener('change', onDpr));
  bag.on(document.fonts, 'loadingdone', refreshAtlas);

  fitNow();

  return {
    term, fit, search, serialize, scheduleFit, fitNow,
    fittedSize(timeoutMs = 400) {
      const hidden = (): boolean => container.offsetWidth === 0 || container.offsetHeight === 0;
      const ready = (): { cols: number; rows: number } | null => {
        if (fitted) return { cols: term.cols, rows: term.rows };
        if (hidden() && lastFitted) { term.resize(lastFitted.cols, lastFitted.rows); return lastFitted; }
        return null;
      };
      const now = ready();
      if (now) return Promise.resolve(now);
      return new Promise((resolve) => {
        const done = (): void => { window.clearTimeout(timer); fitWaiters.delete(check); resolve(ready() ?? { cols: term.cols, rows: term.rows }); };
        const check = (): void => { if (ready()) done(); };
        const timer = window.setTimeout(done, timeoutMs);
        fitWaiters.add(check);
        scheduleFit();
      });
    },
    hasWebgl: () => webgl !== null,
    setRenderer(mode) {
      rendererMode = mode;
      if (disposed) return;
      if (mode === 'dom') disposeWebgl(); else if (shown) enableWebgl();
    },
    setVisible(visible) {
      if (disposed) return;
      shown = visible;
      if (visible) {
        enableWebgl();
        fitNow();
        term.refresh(0, Math.max(0, term.rows - 1));
      } else {
        disposeWebgl();
      }
    },
    dispose() {
      if (disposed) return;
      disposed = true;
      if (raf) cancelAnimationFrame(raf);
      window.clearTimeout(retryTimer);
      bag.dispose();
      disposeWebgl();
      term.dispose();
    },
  };
}
