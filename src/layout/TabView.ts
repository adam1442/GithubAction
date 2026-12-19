import type { Backend, ProfileDef } from '../backend/types';
import type { Settings } from '../app/store';
import { Bag } from '../terminal/lifecycle';
import { TerminalView } from '../terminal/TerminalView';
import { iconSvg } from '../ui/icons';
import { toast } from '../ui/Toasts';
import { paneLabel } from './labels';
import { layout, leaves, resize, UNIT, type Dir, type Edge, type Leaf, type Node, type Rect } from './paneTree';
import type { Tab } from './workspace';

/** Callbacks from the layout renderer into the workspace controller. */
export interface TabViewHost {
  backend: Backend;
  profile(id: string): ProfileDef;
  settings(): Settings;
  restoreContent(leafId: string): string | undefined;
  focusPane(tabId: string, leafId: string): void;
  title(tabId: string, leafId: string, title: string): void;
  size(tabId: string, leafId: string, cols: number, rows: number): void;
  hiddenOutput(tabId: string): void;
  commandDone(tabId: string, exitCode: number | null, durationMs: number): void;
  bell(tabId: string): void;
  split(tabId: string, leafId: string, dir: Dir): void;
  closePane(tabId: string, leafId: string): void;
  zoom(tabId: string, leafId: string): void;
  commitRatio(tabId: string, splitId: string, ratio: number): void;
  swap(tabId: string, a: string, b: string): void;
  move(tabId: string, src: string, target: string, edge: Edge): void;
}

const reducedMotion = () => window.matchMedia('(prefers-reduced-motion: reduce)').matches;
const pct = (n: number) => `${(n * 100).toFixed(4)}%`;
const ACTIONS: { act: string; icon: Parameters<typeof iconSvg>[0]; tip: string }[] = [
  { act: 'splitRight', icon: 'columns', tip: 'Split right' },
  { act: 'splitDown', icon: 'rows', tip: 'Split down' },
  { act: 'zoom', icon: 'maximize2', tip: 'Zoom pane' },
  { act: 'close', icon: 'x', tip: 'Close pane' },
];

/** One pane: header (grip, title, profile chip, actions) + terminal body + focus veil. */
class LeafView {
  readonly el = document.createElement('div');
  view: TerminalView | null = null;
  leaf: Leaf;
  private profile: ProfileDef;
  private readonly body: HTMLElement;
  private readonly titleEl: HTMLElement;
  private readonly chipDot: HTMLElement;
  private readonly chipName: HTMLElement;
  private readonly zoomBtn: HTMLElement;
  private readonly bag = new Bag();
  private visible = false;
  private wantFocus = false;
  private disposed = false;
  private started = false;
  private zoomState: boolean | undefined;

  constructor(private readonly tabId: string, leaf: Leaf, private readonly h: TabViewHost, onGrip: (e: PointerEvent, id: string) => void) {
    this.leaf = leaf;
    this.profile = h.profile(leaf.profileId);
    this.el.className = 'leaf';
    this.el.dataset.pane = leaf.id;
    this.el.innerHTML = `<div class="leaf-header">
        <button class="leaf-grip" tabindex="-1" aria-label="Drag to move pane" title="Drag to move pane">${iconSvg('gripH', 16)}</button>
        <span class="leaf-title"></span>
        <span class="leaf-chip"><i></i><b></b></span>
        <span class="leaf-actions">${ACTIONS.map((a) => `<button class="leaf-btn" data-act="${a.act}" data-tip="${a.tip}" aria-label="${a.tip}" tabindex="-1">${iconSvg(a.icon, 14)}</button>`).join('')}</span>
      </div>
      <div class="leaf-body"></div>
      <div class="leaf-veil"></div>`;
    this.body = this.el.querySelector('.leaf-body') as HTMLElement;
    this.titleEl = this.el.querySelector('.leaf-title') as HTMLElement;
    this.chipDot = this.el.querySelector('.leaf-chip i') as HTMLElement;
    this.chipName = this.el.querySelector('.leaf-chip b') as HTMLElement;
    this.zoomBtn = this.el.querySelector('[data-act="zoom"]') as HTMLElement;
    const header = this.el.querySelector('.leaf-header') as HTMLElement;
    this.bag.on(header, 'click', (e) => {
      const act = (e.target as Element).closest('[data-act]')?.getAttribute('data-act');
      if (!act) return;
      if (act === 'splitRight') h.split(tabId, this.leaf.id, 'row');
      else if (act === 'splitDown') h.split(tabId, this.leaf.id, 'col');
      else if (act === 'zoom') h.zoom(tabId, this.leaf.id);
      else h.closePane(tabId, this.leaf.id);
    });
    this.bag.on(this.el.querySelector('.leaf-grip') as HTMLElement, 'pointerdown', (e) => onGrip(e as PointerEvent, this.leaf.id));
    this.bag.on(this.el, 'pointerdown', () => h.focusPane(tabId, this.leaf.id), true);
  }

  update(leaf: Leaf, profile: ProfileDef, s: Settings, zoomed: boolean): void {
    this.leaf = leaf;
    this.profile = profile;
    this.titleEl.textContent = paneLabel(profile.name, leaf.title);
    this.chipName.textContent = profile.name;
    this.chipDot.style.background = profile.color ?? '';
    this.el.style.setProperty('--leaf-accent', profile.accent ?? '');
    this.el.classList.toggle('has-titles', s.showPaneTitles);
    if (this.zoomState !== zoomed) {
      this.zoomState = zoomed;
      this.zoomBtn.innerHTML = iconSvg(zoomed ? 'minimize2' : 'maximize2', 14);
      this.zoomBtn.setAttribute('data-tip', zoomed ? 'Restore pane' : 'Zoom pane');
    }
    if (this.view) {
      this.view.setProfile(profile);
      this.view.setFontSize(profile.fontSize ?? s.fontSize);
    }
  }

  setRect(r: Rect | null): void {
    if (!r) { this.el.style.display = 'none'; return; }
    const st = this.el.style;
    st.display = '';
    st.left = pct(r.x);
    st.top = pct(r.y);
    st.width = pct(r.w);
    st.height = pct(r.h);
  }

  setFocused(f: boolean): void { this.el.classList.toggle('is-focused', f); }

  setVisible(v: boolean): void {
    this.visible = v;
    this.view?.setVisible(v);
  }

  focus(): void {
    this.wantFocus = true;
    this.view?.focus();
  }

  start(): void {
    if (this.started) return;
    this.started = true;
    void this.mount();
  }

  private async mount(): Promise<void> {
    const { h, profile, leaf } = this;
    const s = h.settings();
    try {
      const view = await TerminalView.create(this.body, {
        backend: h.backend, profile, fontSize: profile.fontSize ?? s.fontSize,
        cwd: leaf.cwd, restoreContent: h.restoreContent(leaf.id),
        leafId: leaf.id,
        onTitle: (t) => h.title(this.tabId, this.leaf.id, t),
        onResize: (c, r) => h.size(this.tabId, this.leaf.id, c, r),
        onBell: () => h.bell(this.tabId),
        onHiddenOutput: () => h.hiddenOutput(this.tabId),
        onCommandDone: (code, ms) => h.commandDone(this.tabId, code, ms),
      });
      if (this.disposed) { view.dispose(); return; }
      this.view = view;
      view.setVisible(this.visible);
      if (this.wantFocus && this.visible) view.focus();
    } catch (err) {
      toast(err instanceof Error ? err.message : 'Could not start the shell', 'danger', { duration: 4200 });
      this.body.innerHTML = `<div class="leaf-error">Could not start <b></b></div>`;
      (this.body.querySelector('b') as HTMLElement).textContent = profile.name;
    }
  }

  dispose(): void {
    this.disposed = true;
    this.view?.dispose();
    this.view = null;
    this.bag.dispose();
    this.el.remove();
  }
}

/** Renders the pane tree of one tab with absolutely-positioned leaves: re-layout never re-parents (or re-renders) a terminal. */
export class TabView {
  readonly layer = document.createElement('div');
  private readonly leafViews = new Map<string, LeafView>();
  private readonly splitters = new Map<string, HTMLElement>();
  private readonly dropPreview = document.createElement('div');
  private readonly zoomBadge = document.createElement('button');
  private readonly bag = new Bag();
  private tab: Tab;
  private visible = false;
  private lastFocus = '';
  private lastZoom: string | undefined;

  constructor(host: HTMLElement, private readonly h: TabViewHost, tab: Tab) {
    this.tab = tab;
    this.layer.className = 'tab-layer is-hidden';
    this.layer.setAttribute('role', 'tabpanel');
    this.layer.id = `panel-${tab.id}`;
    this.layer.setAttribute('aria-labelledby', `tab-${tab.id}`);
    this.dropPreview.className = 'drop-preview';
    this.zoomBadge.className = 'zoom-badge';
    this.zoomBadge.innerHTML = `${iconSvg('minimize2', 13)}<span>Zoomed</span><kbd>Ctrl+Shift+Z</kbd>`;
    this.bag.on(this.zoomBadge, 'click', () => this.h.zoom(this.tab.id, this.tab.zoomedPaneId ?? this.tab.focusedPaneId));
    this.layer.append(this.dropPreview, this.zoomBadge);
    host.append(this.layer);
  }

  get id(): string { return this.tab.id; }
  get leafCount(): number { return this.leafViews.size; }

  update(tab: Tab, visible: boolean): void {
    const wasVisible = this.visible;
    this.tab = tab;
    this.visible = visible;
    const s = this.h.settings();
    const all = leaves(tab.root);
    const live = new Set(all.map((l) => l.id));
    for (const [id, lv] of this.leafViews) if (!live.has(id)) { lv.dispose(); this.leafViews.delete(id); }
    const fresh: LeafView[] = [];
    const zoomed = !!tab.zoomedPaneId;
    for (const l of all) {
      let lv = this.leafViews.get(l.id);
      if (!lv) {
        lv = new LeafView(tab.id, l, this.h, (e, id) => this.beginPaneDrag(e, id));
        this.leafViews.set(l.id, lv);
        this.layer.append(lv.el);
        fresh.push(lv);
      }
      lv.update(l, this.h.profile(l.profileId), s, zoomed);
    }
    this.layer.classList.toggle('is-hidden', !visible);
    this.layer.classList.toggle('is-multi', all.length > 1 && !zoomed);
    this.layer.classList.toggle('has-multiple', all.length > 1);
    this.layer.classList.toggle('is-zoomed', zoomed);
    this.layer.classList.toggle('has-titles', s.showPaneTitles);
    this.layer.style.setProperty('--pane-dim', String(+(1 - s.unfocusedOpacity).toFixed(3)));
    this.applyLayout(tab.root);
    for (const lv of this.leafViews.values()) lv.setFocused(lv.leaf.id === tab.focusedPaneId);
    for (const lv of fresh) lv.start();
    if (!reducedMotion()) {
      if (tab.zoomedPaneId !== this.lastZoom && wasVisible) this.pop(tab.zoomedPaneId ? [tab.zoomedPaneId] : all.map((l) => l.id));
      else if (wasVisible && this.lastZoom === undefined) this.pop(fresh.map((f) => f.leaf.id));
    }
    this.lastZoom = tab.zoomedPaneId;
    const focusedView = this.leafViews.get(tab.focusedPaneId);
    if (visible && focusedView && (!wasVisible || tab.focusedPaneId !== this.lastFocus || fresh.includes(focusedView))) focusedView.focus();
    this.lastFocus = tab.focusedPaneId;
  }

  focusFocused(): void { this.leafViews.get(this.tab.focusedPaneId)?.focus(); }
  focusedView(): TerminalView | null { return this.leafViews.get(this.tab.focusedPaneId)?.view ?? null; }
  viewOf(leafId: string): TerminalView | null { return this.leafViews.get(leafId)?.view ?? null; }
  leafSize(id: string): { w: number; h: number } | null {
    const el = this.leafViews.get(id)?.el;
    return el ? { w: el.clientWidth, h: el.clientHeight } : null;
  }
  scrollback(lines: number): Record<string, string> {
    const out: Record<string, string> = {};
    for (const [id, lv] of this.leafViews) {
      const text = lv.view?.serializeScrollback(lines);
      if (text) out[id] = text;
    }
    return out;
  }

  private pop(ids: string[]): void {
    for (const id of ids) {
      this.leafViews.get(id)?.el.animate(
        [{ opacity: 0.4, transform: 'scale(0.985)' }, { opacity: 1, transform: 'none' }],
        { duration: 200, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)' },
      );
    }
  }

  private applyLayout(root: Node): void {
    const lay = layout(root);
    const z = this.tab.zoomedPaneId;
    for (const [id, lv] of this.leafViews) {
      const r = z ? (id === z ? UNIT : null) : lay.leaves.get(id) ?? null;
      lv.setRect(r);
      lv.setVisible(this.visible && r !== null);
    }
    const wanted = new Set<string>();
    if (!z) {
      for (const [sid, { rect, node }] of lay.splits) {
        wanted.add(sid);
        let el = this.splitters.get(sid);
        if (!el) { el = this.createSplitter(sid, node.dir); this.splitters.set(sid, el); this.layer.append(el); }
        const st = el.style;
        if (node.dir === 'row') {
          st.left = pct(rect.x + rect.w * node.ratio); st.top = pct(rect.y); st.height = pct(rect.h);
        } else {
          st.top = pct(rect.y + rect.h * node.ratio); st.left = pct(rect.x); st.width = pct(rect.w);
        }
      }
    }
    for (const [sid, el] of this.splitters) if (!wanted.has(sid)) { el.remove(); this.splitters.delete(sid); }
  }

  private createSplitter(splitId: string, dir: Dir): HTMLElement {
    const el = document.createElement('div');
    el.className = `splitter is-${dir}`;
    el.setAttribute('role', 'separator');
    el.setAttribute('aria-orientation', dir === 'row' ? 'vertical' : 'horizontal');
    el.addEventListener('dblclick', () => this.h.commitRatio(this.tab.id, splitId, 0.5));
    el.addEventListener('pointerdown', (e) => this.beginSplitterDrag(e, el, splitId));
    return el;
  }

  /** Minimum pane extent in px (~12 cols × 4 rows). */
  private minPx(isRow: boolean): number {
    const fs = this.h.settings().fontSize;
    return isRow ? 12 * fs * 0.62 + 24 : 4 * fs * 1.25 + 24 + (this.h.settings().showPaneTitles ? 24 : 0);
  }

  private beginSplitterDrag(e: PointerEvent, el: HTMLElement, splitId: string): void {
    if (e.button !== 0) return;
    const info = layout(this.tab.root).splits.get(splitId);
    if (!info) return;
    e.preventDefault();
    el.setPointerCapture(e.pointerId);
    const box = this.layer.getBoundingClientRect();
    const { rect, node } = info;
    const isRow = node.dir === 'row';
    const total = isRow ? rect.w * box.width : rect.h * box.height;
    const origin = isRow ? box.left + rect.x * box.width : box.top + rect.y * box.height;
    const lo = Math.min(this.minPx(isRow) / total, 0.5);
    const baseRoot = this.tab.root;
    let latest = node.ratio;
    let pending: number | null = null;
    let raf = 0;
    this.layer.classList.add('is-resizing', isRow ? 'is-resizing-x' : 'is-resizing-y');
    el.classList.add('is-active');
    const frame = () => {
      raf = 0;
      if (pending === null) return;
      latest = Math.min(1 - lo, Math.max(lo, (pending - origin) / total));
      this.applyLayout(resize(baseRoot, splitId, latest));
    };
    const move = (ev: PointerEvent) => { pending = isRow ? ev.clientX : ev.clientY; if (!raf) raf = requestAnimationFrame(frame); };
    const end = () => {
      el.removeEventListener('pointermove', move);
      el.removeEventListener('pointerup', end);
      el.removeEventListener('pointercancel', end);
      if (raf) { cancelAnimationFrame(raf); frame(); }
      this.layer.classList.remove('is-resizing', 'is-resizing-x', 'is-resizing-y');
      el.classList.remove('is-active');
      this.h.commitRatio(this.tab.id, splitId, latest);
    };
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', end);
    el.addEventListener('pointercancel', end);
  }

  /** Drag a pane by its grip: centre of another pane = swap, near an edge = re-split on that edge. */
  private beginPaneDrag(e: PointerEvent, srcId: string): void {
    if (e.button !== 0 || this.leafViews.size < 2 || this.tab.zoomedPaneId) return;
    e.preventDefault();
    const grip = e.currentTarget as HTMLElement;
    grip.setPointerCapture(e.pointerId);
    const srcLeaf = this.leafViews.get(srcId);
    const sx = e.clientX;
    const sy = e.clientY;
    let active = false;
    let target: { id: string; zone: 'center' | Edge } | null = null;
    let last = e;
    let raf = 0;
    const ghost = document.createElement('div');
    ghost.className = 'pane-ghost';
    ghost.textContent = srcLeaf ? paneLabel(this.h.profile(srcLeaf.leaf.profileId).name, srcLeaf.leaf.title) : 'Pane';

    const hit = (ev: PointerEvent): { id: string; zone: 'center' | Edge; rect: Rect } | null => {
      const box = this.layer.getBoundingClientRect();
      const px = (ev.clientX - box.left) / box.width;
      const py = (ev.clientY - box.top) / box.height;
      for (const [id, r] of layout(this.tab.root).leaves) {
        if (px < r.x || px > r.x + r.w || py < r.y || py > r.y + r.h || id === srcId) continue;
        const fx = (px - r.x) / r.w;
        const fy = (py - r.y) / r.h;
        if (fx > 0.25 && fx < 0.75 && fy > 0.25 && fy < 0.75) return { id, zone: 'center', rect: r };
        const d: [Edge, number][] = [['left', fx], ['right', 1 - fx], ['top', fy], ['bottom', 1 - fy]];
        d.sort((a, b) => a[1] - b[1]);
        return { id, zone: d[0][0], rect: r };
      }
      return null;
    };
    const showPreview = (t: ReturnType<typeof hit>) => {
      target = t ? { id: t.id, zone: t.zone } : null;
      if (!t) { this.dropPreview.classList.remove('is-visible'); return; }
      const r = t.rect;
      const z = t.zone;
      const x = z === 'right' ? r.x + r.w / 2 : r.x;
      const y = z === 'bottom' ? r.y + r.h / 2 : r.y;
      const w = z === 'left' || z === 'right' ? r.w / 2 : r.w;
      const hh = z === 'top' || z === 'bottom' ? r.h / 2 : r.h;
      const st = this.dropPreview.style;
      st.left = pct(x); st.top = pct(y); st.width = pct(w); st.height = pct(hh);
      this.dropPreview.classList.toggle('is-swap', z === 'center');
      this.dropPreview.classList.add('is-visible');
    };
    const frame = () => { raf = 0; ghost.style.transform = `translate(${last.clientX + 14}px, ${last.clientY + 14}px)`; showPreview(hit(last)); };
    const cleanup = () => {
      grip.removeEventListener('pointermove', move);
      grip.removeEventListener('pointerup', up);
      grip.removeEventListener('pointercancel', cancel);
      window.removeEventListener('keydown', onKey, true);
      if (raf) cancelAnimationFrame(raf);
      ghost.remove();
      this.dropPreview.classList.remove('is-visible');
      this.layer.classList.remove('is-pane-dragging');
      srcLeaf?.el.classList.remove('is-drag-src');
    };
    const move = (ev: PointerEvent) => {
      last = ev;
      if (!active) {
        if (Math.hypot(ev.clientX - sx, ev.clientY - sy) < 5) return;
        active = true;
        document.body.append(ghost);
        this.layer.classList.add('is-pane-dragging');
        srcLeaf?.el.classList.add('is-drag-src');
      }
      if (!raf) raf = requestAnimationFrame(frame);
    };
    const up = () => {
      const t = target;
      cleanup();
      if (!active || !t) return;
      if (t.zone === 'center') this.h.swap(this.tab.id, srcId, t.id);
      else this.h.move(this.tab.id, srcId, t.id, t.zone);
    };
    const cancel = () => cleanup();
    const onKey = (ev: KeyboardEvent) => { if (ev.key === 'Escape') { ev.stopPropagation(); cleanup(); } };
    grip.addEventListener('pointermove', move);
    grip.addEventListener('pointerup', up);
    grip.addEventListener('pointercancel', cancel);
    window.addEventListener('keydown', onKey, true);
  }

  dispose(): void {
    for (const lv of this.leafViews.values()) lv.dispose();
    this.leafViews.clear();
    this.splitters.forEach((el) => el.remove());
    this.splitters.clear();
    this.bag.dispose();
    this.layer.remove();
  }
}
