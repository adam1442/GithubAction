import { applyBackendRunning, attachShellIntegration, cleanTitle, clearRunning, onCommandFinished, paneCwd, paneShell, setPaneCwd } from './shellIntegration';
import { cwdProfileKind, wslDistroOf, type CwdContext } from './cwd';
import { takeLeafMeta } from '../app/spawnCwd';
import { flavorOf, formatDrop } from './dropPaths';
import type { Backend, ProfileDef, PtyCommandEvent, PtyHandle } from '../backend/types';
import { runCommand } from '../app/commands';
import { matchCommand } from '../app/keybindings';
import { appStore } from '../app/store';
import { settings as settingsApi } from '../app/settings';
import type { Settings } from '../app/settingsSchema';
import { openMenu, uiStore, openModal } from '../app/ui';
import { toXtermTheme } from '../theme/applyTheme';
import { onThemeChange, themeFor } from '../theme/themeStore';
import { toast } from '../ui/Toasts';
import { createTerminal, type TerminalBundle } from './createTerminal';
import { Bag, counters } from './lifecycle';
import { SemanticHighlighter } from './semanticHighlighter';
import { ligatureRanges, termOptionsFrom } from './termOptions';
import { lineCount, sanitizePaste, trimTrailingSpaces } from './clipboard';
import { overlayFontStack } from './fonts';
import { OutputPump } from './outputPump';
import { BIG_PASTE, PASTE_CHUNK, fmtBytes, sliceEnd, writeClipboardLarge, yieldToMain } from './bigText';
import { isAppVisible, onVisibility } from '../app/visibility';
import { registerFlow, unregisterFlow } from './flowStats';
import { markOnce } from '../app/perf';
import { FindBar } from './findBar';
import { linkAtPoint, registerLinkProvider, type LinkMatch } from './links';
import { RtlOverlay, type RtlOptions } from './rtlOverlay';
import { termStatus } from './termStatus';
import { hex6, mix } from '../theme/color';
import { shortcutOf } from '../app/keybindings';
import { iconSvg } from '../ui/icons';
import { getProfile, saveProfile } from '../app/profiles';
import { OutputTail, exitLine, isPowerShell, isWinGetCrash, newSessionId } from './powershellGuard';

export interface TerminalViewOptions {
  backend: Backend;
  profile: ProfileDef;
  fontSize: number;
  cwd?: string;
  /** Serialized scrollback written before the new session starts (optional restore). */
  restoreContent?: string;
  /** Leaf id — key of the per-pane shell state (cwd, running command). */
  leafId: string;
  onTitle(title: string): void;
  onResize(cols: number, rows: number): void;
  onBell(): void;
  /** Fired once per hidden period when output arrives while the pane is not visible. */
  onHiddenOutput(): void;
  /** A command finished (backend OSC 133 D): drives the background-tab badge and the in-app notice. */
  onCommandDone?(exitCode: number | null, durationMs: number): void;
}

const MOUSE_MODES = new Set([9, 1000, 1001, 1002, 1003]);
let audio: AudioContext | null = null;

/** Short sine blip for the audible bell (created lazily, only when a bell actually rings). */
function beep(): void {
  try {
    audio ??= new AudioContext();
    const t = audio.currentTime;
    const osc = audio.createOscillator();
    const gain = audio.createGain();
    osc.frequency.value = 880;
    gain.gain.setValueAtTime(0.0001, t);
    gain.gain.exponentialRampToValueAtTime(0.07, t + 0.01);
    gain.gain.exponentialRampToValueAtTime(0.0001, t + 0.13);
    osc.connect(gain).connect(audio.destination);
    osc.start(t);
    osc.stop(t + 0.15);
  } catch { /* audio blocked until a user gesture */ }
}

function rtlOptionsFrom(s: Settings): RtlOptions {
  return {
    enabled: s.rtlShaping && !s.rtlLegacyDom,
    shapeInput: s.rtlShapeInput,
    paragraph: s.rtlParagraph,
    altScreen: s.rtlAltScreen,
    digits: s.rtlDigits,
    fontStack: overlayFontStack(s.fontFamily, s.persianFont),
    drawBoldBright: s.drawBoldBright,
  };
}

/** One terminal pane: xterm + PTY session wiring, flow control, copy/paste, exit/restart, leak-free disposal. */
export class TerminalView {
  readonly pane = document.createElement('div');
  private readonly termHost = document.createElement('div');
  private bundle!: TerminalBundle;
  private pty: PtyHandle | null = null;
  private sessionOffs: (() => void)[] = [];
  private readonly bag = new Bag();
  private exited = false;
  private visible = false;
  private hiddenFlagged = false;
  /** True when the backend reports command start/finish itself (desktop); otherwise the OSC stream is the only source. */
  private backendEvents = false;
  private disposed = false;
  private highlighter: SemanticHighlighter | null = null;
  private ligatureId: number | null = null;
  private blinkTimer = 0;
  private pump: OutputPump | null = null;
  private errorCard: HTMLElement | null = null;
  private pasteGen = 0;
  private rtl: RtlOverlay | null = null;
  private find: FindBar | null = null;
  private linkTip: HTMLDivElement | null = null;
  private focused = false;
  /** WT_SESSION of this pane: stable across restarts of its shell. */
  private readonly sessionId = newSessionId();
  private spawnedAt = 0;
  private tail: OutputTail | null = null;
  private guardForced = false;
  private guardRetried = false;
  private rtlActive = false;
  private mouseApp = false;
  private alt = false;

  private constructor(host: HTMLElement, private o: TerminalViewOptions) {
    this.pane.className = 'pane';
    this.termHost.className = 'term-host';
    this.pane.append(this.termHost);
    host.append(this.pane);
  }

  static async create(host: HTMLElement, o: TerminalViewOptions): Promise<TerminalView> {
    const view = new TerminalView(host, o);
    try {
      await view.init();
    } catch (err) {
      view.dispose();
      throw err;
    }
    return view;
  }

  get term() { return this.bundle.term; }

  private async init(): Promise<void> {
    const { backend } = this.o;
    this.bundle = await createTerminal(this.termHost, {
      fontSize: this.o.fontSize,
      theme: toXtermTheme(themeFor(this.o.profile), appStore.get().settings),
      settings: appStore.get().settings,
      onWebglLost: () => toast('GPU renderer unavailable — switched to the compatibility renderer', 'warn', { once: 'webgl-lost', duration: 4200 }),
    });
    counters.terminals++;
    const { term } = this.bundle;
    if (this.disposed) { this.dispose(); return; }

    this.bag.add(term.onData((d) => this.onInput(d)));
    this.bag.add(term.onBinary((d) => this.pty?.write(Uint8Array.from(d, (ch) => ch.charCodeAt(0)))));
    this.bag.add(term.onTitleChange((t) => this.o.onTitle(cleanTitle(t))));
    this.bag.add(attachShellIntegration(term, this.o.leafId, this.o.cwd ?? null, this.cwdContext()));
    this.bag.add(term.onBell(() => this.ring()));
    term.options.linkHandler = {
      allowNonHttpProtocols: true,
      activate: (_e, uri) => {
        const safe = /^(https?|file):/i.test(uri);
        if (!safe && !window.confirm(`Open this link?\n\n${uri.slice(0, 300)}`)) return;
        void this.o.backend.system.openExternal(uri).catch(() => undefined);
      },
    };
    this.bag.add(term.onResize(({ cols, rows }) => { this.sendSize(); this.o.onResize(cols, rows); }));
    term.attachCustomKeyEventHandler((e) => this.handleKey(e));

    this.bag.on(this.pane, 'mousedown', (e) => {
      if ((e.target as Element).closest('.find-bar')) return;
      if ((e as MouseEvent).button === 1 && appStore.get().settings.middleClickPaste) e.preventDefault(); // no browser autoscroll
      queueMicrotask(() => term.focus());
    });
    this.bag.on(this.pane, 'auxclick', (e) => {
      const m = e as MouseEvent;
      if (m.button !== 1 || !appStore.get().settings.middleClickPaste || (m.target as Element).closest('.find-bar')) return;
      if (this.appOwnsMouse() && !m.shiftKey) return; // forwarded to the app
      m.preventDefault();
      void this.paste();
    });
    this.bag.on(this.pane, 'contextmenu', (e) => {
      e.preventDefault(); // the browser menu never shows
      if ((e.target as Element).closest('.find-bar')) return;
      this.contextMenu(e as MouseEvent);
    });
    this.bag.on(this.pane, 'mouseup', () => {
      if (appStore.get().settings.copyOnSelect && term.hasSelection()) void this.o.backend.clipboard.writeText(this.selectionText());
    });
    // intercept native paste (Ctrl+V / middle-click paste) to apply trim + multi-line warning
    this.bag.on(term.element!, 'paste', (e) => {
      const text = (e as ClipboardEvent).clipboardData?.getData('text/plain');
      if (text === undefined || text === '') return;
      e.preventDefault();
      e.stopImmediatePropagation();
      this.pasteText(text);
    }, true);
    this.bag.add(term.parser.registerCsiHandler({ prefix: '?', final: 'h' }, (params) =>
      !appStore.get().settings.mouseReporting && params.length > 0 && params.every((p) => typeof p === 'number' && MOUSE_MODES.has(p))));
    this.bag.on(this.pane, 'wheel', (e) => {
      const w = e as WheelEvent;
      const s = appStore.get().settings;
      const held = s.fastScrollModifier === 'ctrl' ? w.ctrlKey : s.fastScrollModifier === 'shift' ? w.shiftKey : false;
      if (!held || term.buffer.active.type === 'alternate' || term.modes.mouseTrackingMode !== 'none') return;
      w.preventDefault();
      w.stopImmediatePropagation();
      term.scrollLines(Math.round((w.deltaY / 40) * s.scrollSensitivity * s.fastScrollSensitivity) || Math.sign(w.deltaY));
    }, { capture: true, passive: false });
    this.bag.add(term.onData(() => this.armBlink()));
    this.bag.add(settingsApi.subscribe((s) => { this.applySettings(s); this.armBlink(); }));
    this.bag.add(onVisibility((v) => this.onAppVisible(v)));
    this.bag.on(window, 'focus', () => this.syncBackend());
    this.bag.add(onCommandFinished((e) => { if (e.leafId === this.o.leafId && !this.backendEvents) this.o.onCommandDone?.(e.exitCode, e.durationMs ?? 0); }));
    this.bag.add(onThemeChange(() => this.refreshTheme()));

    this.rtl = new RtlOverlay(term, rtlOptionsFrom(appStore.get().settings));
    this.rtl.onActive = (a) => { this.rtlActive = a; this.publishStatus(); };
    this.bag.add(() => { this.rtl?.dispose(); this.rtl = null; });
    this.bag.on(document.fonts, 'loadingdone', () => this.rtl?.invalidate());
    this.bag.add(registerLinkProvider(term, {
      activation: () => appStore.get().settings.linkActivation,
      openUrl: (u) => { void backend.system.openExternal(u); },
      openFile: (m) => this.openFile(m),
      hover: (m, ev) => this.showLinkTip(m, ev),
      leave: () => this.hideLinkTip(),
    }));
    this.bag.add(() => { this.find?.dispose(); this.find = null; this.linkTip?.remove(); this.linkTip = null; });
    this.bag.add(term.onWriteParsed(() => this.checkModes()));
    if (term.textarea) {
      this.bag.on(term.textarea, 'focus', () => { this.focused = true; this.publishStatus(); this.armBlink(); });
      this.bag.on(term.textarea, 'blur', () => { this.focused = false; });
    }

    this.highlighter = new SemanticHighlighter(term);
    this.bag.add(() => { this.highlighter?.dispose(); this.highlighter = null; window.clearTimeout(this.blinkTimer); });
    this.applySettings(appStore.get().settings);
    this.armBlink();
    this.refreshTheme();

    this.o.onResize(term.cols, term.rows);
    if (this.o.restoreContent) term.write(`${this.o.restoreContent}\r\n\x1b[2m── previous session ──\x1b[0m\r\n`);
    await this.startSession();
    if (this.disposed) return;
    this.pane.classList.add('is-ready');
    markOnce('terminal-ready');
    this.bundle.setVisible(this.visible);
    this.highlighter?.setVisible(this.visible);
  }

  private handleKey(e: KeyboardEvent): boolean {
    if (e.type !== 'keydown') return true;
    if (e.isComposing || e.keyCode === 229) return true; // IME composition belongs to xterm, never to app shortcuts
    const s = appStore.get().settings;
    const key = e.key.toLowerCase();
    if (e.ctrlKey && !e.shiftKey && !e.altKey && key === 'c' && s.smartCtrlC && this.term.hasSelection()) { void this.copySelection(); return false; }
    if (e.ctrlKey && !e.altKey && key === 'v') return e.shiftKey ? false : !s.smartCtrlV; // native paste event → sanitised bracketed paste
    const cmd = matchCommand(e);
    if (!cmd) return true;
    if (!cmd.nativeKey) { e.preventDefault(); void runCommand(cmd.id); }
    return false;
  }

  private onInput(data: string): void {
    if (data === '\x03') this.pasteGen++; // Ctrl+C cancels a paste in flight
    if (this.exited) {
      if (data === '\r') void this.restart();
      return;
    }
    this.pty?.write(data);
  }

  private spawns = 0;

  private cwdContext(): CwdContext {
    return { profileKind: cwdProfileKind(this.o.profile), wslDistro: wslDistroOf(this.o.profile.args) };
  }

  private async startSession(): Promise<void> {
    const { term } = this.bundle;
    const { profile } = this.o;
    // the shell starts at the pane's real laid-out size (prompts with right-aligned segments are rendered once, correctly)
    const size = await this.bundle.fittedSize();
    if (this.disposed) return;
    const meta = this.spawns++ === 0 ? takeLeafMeta(this.o.leafId) : null;
    const live = meta ? null : paneCwd(this.o.leafId); // a restarted shell resumes in the directory the pane was last seen in
    const cwd = live ?? (this.o.cwd || appStore.get().settings.startDirectory || undefined);
    const cwdSource = live ? 'osc' : cwd ? (this.o.cwd ? meta?.cwdSource ?? 'request' : 'profile') : 'profile';
    let pty: PtyHandle;
    try {
      pty = await this.o.backend.spawn({ profileId: profile.id, profile: this.guardForced ? { ...profile, guardOverride: true } : profile, sessionId: this.sessionId, cwd, cwdSource, origin: meta?.origin ?? 'recovery', cols: size.cols, rows: size.rows });
    } catch (err) {
      if (!this.disposed) this.showSpawnError(err);
      return;
    }
    this.hideSpawnError();
    if (this.disposed) { void pty.kill(); return; }
    this.pty = pty;
    counters.ptys++;
    if (pty.usedCwd) setPaneCwd(this.o.leafId, pty.usedCwd, this.cwdContext()); // what the backend really used (validated, may differ from the request)
    else if (!paneCwd(this.o.leafId)) void pty.getCwd().then((c) => { if (c && !this.disposed) setPaneCwd(this.o.leafId, c, this.cwdContext()); }, () => undefined);
    this.exited = false;
    this.spawnedAt = performance.now();
    this.tail = isPowerShell(profile) ? new OutputTail() : null;
    // PTY → microtask merge → ≤ 64 KB term.write(cb) → pty.ack. No rAF / timers / focus checks anywhere on this path (Fix 03).
    const pump = new OutputPump({ write: (chunk, done) => term.write(chunk, done), ack: (n) => pty.ack(n), isHidden: () => !isAppVisible() });
    this.pump = pump;
    registerFlow(this.o.leafId, pump, pty);
    this.backendEvents = typeof pty.onCommand === 'function';
    this.sessionOffs = [
      pty.onData((d) => {
        if (!this.visible && !this.hiddenFlagged) { this.hiddenFlagged = true; this.o.onHiddenOutput(); }
        this.tail?.push(d, performance.now() - this.spawnedAt);
        pump.push(d);
      }),
      pty.onExit((code) => this.onExit(code)),
      pty.onCommand?.((e) => this.onBackendCommand(e)) ?? (() => undefined),
      () => { pump.dispose(); unregisterFlow(this.o.leafId, pump); if (this.pump === pump) this.pump = null; },
    ];
  }

  /** PTY resize guard: never from a hidden / minimised / 0-sized pane, never with a degenerate size. */
  private sendSize(): void {
    const { cols, rows } = this.term;
    if (!this.pty || !isAppVisible() || !Number.isFinite(cols) || !Number.isFinite(rows) || cols < 2 || rows < 1) return;
    if (this.pane.offsetWidth === 0 || this.pane.offsetHeight === 0) return;
    this.pty.resize(cols, rows);
  }

  private onBackendCommand(e: PtyCommandEvent): void {
    if (e.kind === 'started') { applyBackendRunning(this.o.leafId, true, null, null); return; }
    applyBackendRunning(this.o.leafId, false, e.exitCode, e.durationMs);
    this.o.onCommandDone?.(e.exitCode, e.durationMs);
  }

  /** The backend is authoritative for "is a command running": flush its queue and correct a stale spinner. */
  private syncBackend(): void {
    const pty = this.pty;
    if (!pty || this.disposed) return;
    pty.resume?.();
    void pty.state?.().then((s) => {
      if (s && !this.disposed && this.pty === pty && s.running !== !!paneShell.get()[this.o.leafId]?.commandRunning) applyBackendRunning(this.o.leafId, s.running, s.lastExit, s.lastDurationMs);
    }, () => undefined);
  }

  /** Friendly in-pane card when the profile's process cannot be started. */
  private showSpawnError(err: unknown): void {
    this.hideSpawnError();
    const { profile } = this.o;
    const card = document.createElement('div');
    card.className = 'spawn-err';
    card.setAttribute('role', 'alert');
    const inner = document.createElement('div');
    inner.className = 'spawn-err-card';
    const ico = document.createElement('span');
    ico.className = 'spawn-err-ico';
    ico.innerHTML = iconSvg('alertTriangle', 18);
    const title = document.createElement('h3');
    title.textContent = `Couldn't start ${profile.name}`;
    const msg = document.createElement('p');
    msg.className = 'spawn-err-msg';
    msg.textContent = err instanceof Error ? err.message : String(err);
    const actions = document.createElement('div');
    actions.className = 'spawn-err-actions';
    const retry = document.createElement('button');
    retry.className = 'se-btn is-primary';
    retry.textContent = 'Retry';
    retry.addEventListener('click', () => { this.hideSpawnError(); void this.startSession().then(() => this.term.focus()); });
    const edit = document.createElement('button');
    edit.className = 'se-btn';
    edit.textContent = 'Edit profile';
    edit.addEventListener('click', () => openModal({ kind: 'profileEditor', profileId: profile.id }));
    actions.append(retry, edit);
    inner.append(ico, title, msg, actions);
    card.append(inner);
    this.pane.append(card);
    this.errorCard = card;
    retry.focus();
  }

  private hideSpawnError(): void {
    this.errorCard?.remove();
    this.errorCard = null;
  }

  /** Window shown again: ONE catch-up pass (backend state, highlighter, repaint, RTL overlay, last valid PTY size); while hidden none of these ran. */
  private onAppVisible(visible: boolean): void {
    if (!visible || this.disposed) return;
    this.syncBackend();
    this.highlighter?.setVisible(this.visible);
    if (!this.visible) return;
    this.term.refresh(0, Math.max(0, this.term.rows - 1));
    this.rtl?.invalidate();
    this.bundle.scheduleFit();
    this.sendSize();
  }

  private endSession(): void {
    this.sessionOffs.forEach((off) => off());
    this.sessionOffs = [];
    if (this.pty) { counters.ptys--; this.pty = null; }
  }

  private onExit(code: number | null): void {
    this.exited = true;
    clearRunning(this.o.leafId);
    this.pump?.flushNow();
    const crashed = !this.guardRetried && this.tail !== null && isWinGetCrash(code, this.tail.text(), performance.now() - this.spawnedAt);
    this.endSession();
    if (crashed) { void this.recoverFromWinGetCrash(); return; }
    this.term.write(exitLine(code));
  }

  /** PowerShell 7 died at startup because of the WinGet "command not found" module: enable the guard for this profile and respawn ONCE. */
  private async recoverFromWinGetCrash(): Promise<void> {
    this.guardRetried = true;
    this.guardForced = true;
    saveProfile({ ...(getProfile(this.o.profile.id) ?? this.o.profile), guardOverride: true });
    this.showGuardCard();
    await this.restart();
  }

  private showGuardCard(): void {
    const card = document.createElement('div');
    card.className = 'guard-card';
    card.setAttribute('role', 'status');
    const ico = document.createElement('span');
    ico.className = 'guard-card-ico';
    ico.innerHTML = iconSvg('shieldCheck', 16);
    const body = document.createElement('div');
    body.className = 'guard-card-body';
    const title = document.createElement('strong');
    title.textContent = 'PowerShell was restarted';
    body.append(title, 'PowerShell crashed because of the WinGet suggestions module. Kekenik enabled its compatibility guard and restarted the shell.');
    const close = document.createElement('button');
    close.className = 'guard-card-close';
    close.setAttribute('aria-label', 'Dismiss');
    close.innerHTML = iconSvg('x', 14);
    const dismiss = (): void => card.remove();
    close.addEventListener('click', () => { dismiss(); this.term.focus(); });
    card.append(ico, body, close);
    this.pane.append(card);
    window.setTimeout(dismiss, 20_000);
  }

  async restart(): Promise<void> {
    const old = this.pty;
    this.endSession();
    await old?.kill().catch(() => undefined);
    this.term.reset();
    await this.startSession();
  }

  /** Large pastes go to the PTY in 16 KB slices with a yield between them (UI stays responsive; Ctrl+C cancels). */
  private async sendBigPaste(text: string): Promise<void> {
    const gen = ++this.pasteGen;
    const body = text.replace(/\r?\n/g, '\r');
    const bracketed = this.term.modes.bracketedPasteMode;
    toast(`Pasting ${fmtBytes(body.length)}…`, 'info', { duration: 1600 });
    if (bracketed) this.onInput('\x1b[200~');
    for (let i = 0; i < body.length;) {
      if (this.disposed || gen !== this.pasteGen) return;
      const end = sliceEnd(body, i, PASTE_CHUNK);
      this.onInput(body.slice(i, end));
      i = end;
      await yieldToMain();
    }
    if (this.disposed || gen !== this.pasteGen) return;
    if (bracketed) this.onInput('\x1b[201~');
    this.term.focus();
  }

  private selectionText(): string {
    const text = this.term.getSelection();
    return appStore.get().settings.copyTrimTrailing ? trimTrailingSpaces(text) : text;
  }

  /** Copies the selection (logical text, never visual order), clears it and shows a tiny chip near `at` / the cursor. */
  async copySelection(at?: { x: number; y: number }): Promise<void> {
    const text = this.selectionText();
    if (!text) return;
    try {
      await writeClipboardLarge(this.o.backend, text);
    } catch {
      toast('Clipboard access was blocked by the browser', 'warn');
      return;
    }
    this.term.clearSelection();
    this.chip('Copied', at);
  }

  private cursorPoint(): { x: number; y: number } {
    const r = (this.term.element?.querySelector('.xterm-screen') ?? this.pane).getBoundingClientRect();
    const b = this.term.buffer.active;
    return { x: r.left + ((b.cursorX + 1) / this.term.cols) * r.width, y: r.top + (b.cursorY / this.term.rows) * r.height };
  }

  private chip(text: string, at?: { x: number; y: number }): void {
    const box = this.pane.getBoundingClientRect();
    const p = at ?? this.cursorPoint();
    const el = document.createElement('div');
    el.className = 'copy-chip';
    el.innerHTML = iconSvg('check', 12, 2);
    el.append(document.createTextNode(text));
    el.style.left = `${Math.max(6, Math.min(box.width - 96, p.x - box.left + 10))}px`;
    el.style.top = `${Math.max(6, p.y - box.top - 34)}px`;
    this.pane.append(el);
    el.addEventListener('animationend', () => el.remove(), { once: true });
  }

  async paste(): Promise<void> {
    let text = '';
    try { text = await this.o.backend.clipboard.readText(); } catch { /* permission denied: handled below */ }
    if (text) this.pasteText(text);
    else toast('Clipboard is empty or access was blocked — try Ctrl+Shift+V', 'warn');
  }

  /** Sanitises (control chars out, `\r\n` → `\n`), applies the paste settings and sends the text (bracketed when the app asked for it). */
  private pasteText(raw: string): void {
    const s = appStore.get().settings;
    let text = sanitizePaste(raw);
    if (s.pasteTrim) text = trimTrailingSpaces(text);
    if (!text) return;
    const lines = lineCount(text);
    if (s.pasteWarnMultiline && lines > 1) {
      uiStore.set({ modal: { kind: 'pasteConfirm', text, lines, accept: () => { uiStore.set({ modal: null }); this.sendPaste(text); } } });
      return;
    }
    this.sendPaste(text);
  }

  /** Explorer drag & drop: types the quoted path(s); one folder dropped on an idle prompt becomes `cd <folder>`. */
  dropPaths(paths: string[], dirs: boolean[]): void {
    const idle = !paneShell.get()[this.o.leafId]?.commandRunning;
    const text = formatDrop(paths, flavorOf(this.o.profile.kind, this.o.profile.command), paths.length === 1 && dirs[0] === true && idle);
    if (!text) return;
    this.sendPaste(text);
    this.focus();
  }

  private sendPaste(text: string): void {
    if (text.length > BIG_PASTE) { void this.sendBigPaste(text); return; }
    if (appStore.get().settings.bracketedPaste) this.term.paste(text);
    else this.onInput(text.replace(/\r?\n/g, '\r'));
    this.term.focus();
  }

  /** True when the foreground app receives mouse events (Shift bypasses it for selection / paste). */
  private appOwnsMouse(): boolean {
    return appStore.get().settings.mouseReporting && this.term.modes.mouseTrackingMode !== 'none';
  }

  /** Windows-Terminal style: selection → copy + clear, otherwise paste. In app mouse mode a plain right-click belongs to the app. */
  private contextMenu(e: MouseEvent): void {
    const mode = appStore.get().settings.rightClick;
    const has = this.term.hasSelection();
    const at = { x: e.clientX, y: e.clientY };
    if (this.appOwnsMouse() && !e.shiftKey && !has) return;
    if (mode === 'paste') { void this.paste(); return; }
    if (mode === 'copy-paste') { if (has) void this.copySelection(at); else void this.paste(); return; }
    const link = linkAtPoint(this.term, e.clientX, e.clientY);
    const key = (id: string): string | undefined => shortcutOf(id);
    openMenu({
      x: e.clientX, y: e.clientY,
      items: [
        { type: 'item', label: 'Copy', icon: 'copy', shortcut: key('terminal.copy'), disabled: !has, onSelect: () => void this.copySelection(at) },
        { type: 'item', label: 'Paste', icon: 'clipboard', shortcut: key('terminal.paste'), onSelect: () => void this.paste() },
        { type: 'item', label: 'Select all', icon: 'check', shortcut: key('terminal.selectAll'), onSelect: () => this.selectAll() },
        { type: 'sep' },
        { type: 'item', label: 'Search selection', icon: 'search', shortcut: key('find.open'), disabled: !has, onSelect: () => this.openFind() },
        ...(link ? [{ type: 'item' as const, label: link.kind === 'url' ? 'Open link' : 'Open path', icon: 'link', onSelect: () => (link.kind === 'url' ? void this.o.backend.system.openExternal(link.text) : this.openFile(link)) }] : []),
        { type: 'sep' },
        { type: 'item', label: 'Split right', icon: 'columns', shortcut: key('pane.splitRight'), onSelect: () => void runCommand('pane.splitRight') },
        { type: 'item', label: 'Split down', icon: 'rows', shortcut: key('pane.splitDown'), onSelect: () => void runCommand('pane.splitDown') },
        { type: 'sep' },
        { type: 'item', label: 'Clear buffer', icon: 'trash', shortcut: key('terminal.clearBuffer'), onSelect: () => this.clearBuffer() },
        { type: 'item', label: 'Reset terminal', icon: 'rotateCcw', onSelect: () => this.resetTerminal() },
        { type: 'sep' },
        { type: 'item', label: 'Settings…', icon: 'sliders', shortcut: key('app.settings'), onSelect: () => void runCommand('app.settings') },
      ],
    });
  }

  // ---- links ----
  private openFile(m: LinkMatch): void {
    const where = `${m.path ?? m.text}${m.line ? `:${m.line}${m.col ? `:${m.col}` : ''}` : ''}`;
    if (this.o.backend.kind === 'mock') toast(`Would open in editor · ${where}`, 'info', { duration: 2600 });
    else void this.o.backend.system.openExternal(m.path ?? m.text);
  }

  private showLinkTip(m: LinkMatch, ev: MouseEvent): void {
    const tip = this.linkTip ?? (this.linkTip = Object.assign(document.createElement('div'), { className: 'link-tip' }));
    const click = appStore.get().settings.linkActivation === 'click';
    tip.innerHTML = click ? '' : '<kbd>Ctrl</kbd>+';
    tip.append(document.createTextNode(`${click ? 'Click' : 'Click'} to open${m.line ? ` · line ${m.line}` : ''}`));
    const box = this.pane.getBoundingClientRect();
    tip.style.left = `${Math.max(6, Math.min(box.width - 190, ev.clientX - box.left + 12))}px`;
    tip.style.top = `${Math.max(6, ev.clientY - box.top - 34)}px`;
    if (!tip.isConnected) this.pane.append(tip);
    requestAnimationFrame(() => tip.classList.add('is-on'));
  }

  private hideLinkTip(): void { this.linkTip?.classList.remove('is-on'); }

  // ---- find / selection / reset ----
  get findOpen(): boolean { return !!this.find?.isOpen; }
  /** True while a full-screen app owns the keyboard (Ctrl+F stays with the app). */
  appCapturing(): boolean { return this.alt; }

  openFind(): void {
    this.find ??= new FindBar(this.pane, {
      term: this.term,
      search: this.bundle.search,
      colors: () => {
        const th = themeFor(this.o.profile);
        const bg = hex6(th.terminal.background);
        const a = hex6(th.accent.from);
        const b = hex6(th.accent.to);
        return { match: mix(bg, b, 0.42), matchBorder: mix(bg, b, 0.75), active: mix(bg, a, 0.7), activeBorder: a, ruler: b };
      },
      onClose: () => this.term.focus(),
    });
    this.find.open(this.term.hasSelection() ? this.term.getSelection() : undefined);
  }

  findStep(dir: 'next' | 'prev'): void { this.find?.step(dir); }
  selectAll(): void { this.term.selectAll(); this.term.focus(); }
  resetTerminal(): void { this.term.reset(); this.pty?.write('\x0c'); }

  // ---- status mirror ----
  private checkModes(): void {
    const mouse = this.appOwnsMouse();
    const alt = this.term.buffer.active.type === 'alternate';
    if (mouse === this.mouseApp && alt === this.alt) return;
    this.mouseApp = mouse;
    this.alt = alt;
    this.publishStatus();
  }

  private publishStatus(): void {
    if (!this.focused) return;
    const cur = termStatus.get();
    if (cur.rtl !== this.rtlActive || cur.mouse !== this.mouseApp || cur.alt !== this.alt) termStatus.set({ rtl: this.rtlActive, mouse: this.mouseApp, alt: this.alt });
  }

  private ring(): void {
    if (!this.visible) this.o.onBell();
    const mode = appStore.get().settings.bell;
    if (mode === 'sound') beep();
    else if (mode === 'visual' && this.visible) {
      this.pane.classList.remove('bell-flash');
      void this.pane.offsetWidth; // restart the one-shot animation
      this.pane.classList.add('bell-flash');
      this.pane.addEventListener('animationend', () => this.pane.classList.remove('bell-flash'), { once: true });
    }
  }

  /** Cursor blinks while you work; optionally stops N seconds after the last keystroke (one-shot timer, never periodic). */
  private armBlink(): void {
    const s = appStore.get().settings;
    window.clearTimeout(this.blinkTimer);
    if (!s.cursorBlink) return;
    this.term.options.cursorBlink = true;
    if (s.cursorBlinkStopSec > 0) this.blinkTimer = window.setTimeout(() => { this.term.options.cursorBlink = false; }, s.cursorBlinkStopSec * 1000);
  }

  private applySettings(s: Settings): void {
    if (!this.bundle) return;
    const { term } = this.bundle;
    const { fontFamily, fontWeight, lineHeight, letterSpacing } = termOptionsFrom(s);
    const before = `${term.options.fontFamily}|${term.options.fontWeight}|${term.options.lineHeight}|${term.options.letterSpacing}`;
    const opts = termOptionsFrom(s) as Record<string, unknown>;
    for (const [k, v] of Object.entries(opts)) (term.options as Record<string, unknown>)[k] = v;
    if (before !== `${fontFamily}|${fontWeight}|${lineHeight}|${letterSpacing}`) this.bundle.scheduleFit();
    this.bundle.setRenderer(s.rtlLegacyDom ? 'dom' : s.renderer);
    this.rtl?.configure(rtlOptionsFrom(s));
    if (s.ligatures && this.ligatureId === null) this.ligatureId = term.registerCharacterJoiner(ligatureRanges);
    else if (!s.ligatures && this.ligatureId !== null) { term.deregisterCharacterJoiner(this.ligatureId); this.ligatureId = null; }
    this.armBlink();
    this.refreshHighlighter();
  }

  private refreshHighlighter(): void {
    const s = appStore.get().settings;
    this.highlighter?.configure({ settings: s.highlight, theme: themeFor(this.o.profile), vibrant: s.vibrantAnsi });
  }

  /** Theme = profile override or the global theme; updates xterm, the pane background and the highlighter palette. */
  private refreshTheme(): void {
    if (!this.bundle) return;
    const s = appStore.get().settings;
    const theme = themeFor(this.o.profile);
    const x = toXtermTheme(theme, s);
    this.term.options.theme = x;
    this.pane.style.setProperty('--term-bg', x.background ?? '');
    this.rtl?.invalidate();
    this.refreshHighlighter();
  }

  clearBuffer(): void { this.term.clear(); }
  focus(): void { if (this.bundle) this.term.focus(); }
  /** Types a command line into the shell exactly as the user would (visible output, real history). */
  typeCommand(text: string): void { this.pty?.write(text + '\r'); }
  async getCwd(): Promise<string | null> { return (await this.pty?.getCwd()) ?? null; }
  /** Last `lines` lines of scrollback as VT sequences (optional session restore). */
  serializeScrollback(lines: number): string { return this.bundle.serialize.serialize({ scrollback: lines }); }

  /** Show/hide: visible panes render with WebGL, hidden ones drop it (the buffer stays alive). */
  setVisible(v: boolean): void {
    if (v === this.visible) return;
    this.visible = v;
    if (v) this.hiddenFlagged = false;
    this.bundle?.setVisible(v);
    this.highlighter?.setVisible(v);
  }

  get fontSize(): number { return this.term.options.fontSize ?? this.o.fontSize; }
  setFontSize(size: number): void {
    if (!this.bundle || this.term.options.fontSize === size) return;
    this.term.options.fontSize = size;
    this.bundle.scheduleFit();
    this.rtl?.invalidate();
  }

  setProfile(profile: ProfileDef): void {
    const themeChanged = this.o.profile.themeId !== profile.themeId;
    this.o = { ...this.o, profile };
    if (themeChanged) this.refreshTheme();
  }

  dispose(): void {
    if (this.disposed && !this.bundle) return;
    const wasCreated = !!this.bundle;
    this.disposed = true;
    this.endSession();
    void this.pty?.kill();
    if (wasCreated) {
      if (this.focused) termStatus.set({ rtl: false, mouse: false, alt: false });
      this.bag.dispose();
      this.bundle.dispose();
      counters.terminals--;
    }
    this.pane.remove();
    this.bundle = undefined as unknown as TerminalBundle; // makes a second dispose() a no-op
  }
}
