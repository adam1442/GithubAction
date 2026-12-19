import { useEffect, useLayoutEffect, useRef, useState } from 'preact/hooks';
import { activateTabById, closeTabById, renameTabTo, reorderTab, startRename } from '../app/actions';
import { getController } from '../app/controller';
import { appStore } from '../app/store';
import { uiStore } from '../app/ui';
import { leaves } from '../layout/paneTree';
import type { Tab } from '../layout/workspace';
import { Icon } from './icons';
import { TabGit } from './git/GitChrome';
import { useStore } from './hooks';
import { openColorMenu, openTabContextMenu, openTabListMenu, tabIcon, tabLabel } from './menus';
import { beginReorder } from './reorder';

const GHOST_MS = 170;
interface Row { tab: Tab; ghost: boolean }

function RenameInput({ initial, onDone }: { initial: string; onDone(v: string | null): void }) {
  const ref = useRef<HTMLInputElement>(null);
  const done = useRef(false);
  useEffect(() => { ref.current?.focus(); ref.current?.select(); }, []);
  const finish = (v: string | null) => { if (done.current) return; done.current = true; onDone(v); };
  return (
    <input
      ref={ref} class="tab-rename" value={initial} maxLength={60} spellcheck={false} aria-label="Tab name"
      onKeyDown={(e) => { e.stopPropagation(); if (e.key === 'Enter') finish((e.currentTarget as HTMLInputElement).value); else if (e.key === 'Escape') finish(null); }}
      onBlur={(e) => finish((e.currentTarget as HTMLInputElement).value)}
      onPointerDown={(e) => e.stopPropagation()}
      onDblClick={(e) => e.stopPropagation()}
    />
  );
}

export function TabStrip() {
  const ws = useStore(appStore, (s) => s.workspace);
  useStore(appStore, (s) => s.profiles); // re-render when profile names/colours change
  const flags = useStore(appStore, (s) => s.flags);
  const renaming = useStore(uiStore, (s) => s.renamingTabId);
  const [, force] = useState(0);
  const [ov, setOv] = useState({ over: false, left: false, right: false });
  const scroller = useRef<HTMLDivElement>(null);
  const indicator = useRef<HTMLDivElement>(null);
  const strip = useRef<HTMLDivElement>(null);
  const prev = useRef<Tab[]>(ws.tabs);
  const ghosts = useRef<{ tab: Tab; index: number }[]>([]);
  const measured = useRef(false);
  const [ready, setReady] = useState(false);

  // Removed tabs stay in the list as non-interactive "ghosts" while their close animation plays.
  if (prev.current !== ws.tabs) {
    const removed = prev.current.map((tab, index) => ({ tab, index })).filter((x) => !ws.tabs.some((t) => t.id === x.tab.id));
    if (removed.length) {
      ghosts.current = [...ghosts.current, ...removed];
      setTimeout(() => { ghosts.current = ghosts.current.filter((g) => !removed.includes(g)); force((n) => n + 1); }, GHOST_MS);
    }
    prev.current = ws.tabs;
  }
  const rows: Row[] = ws.tabs.map((tab) => ({ tab, ghost: false }));
  [...ghosts.current].sort((a, b) => a.index - b.index).forEach((g) => rows.splice(Math.min(g.index, rows.length), 0, { tab: g.tab, ghost: true }));
  const active = ws.tabs.find((t) => t.id === ws.activeTabId);

  const measure = (snap: boolean) => {
    const sc = scroller.current;
    const ind = indicator.current;
    if (!sc || !ind) return;
    const el = sc.querySelector<HTMLElement>('.tab.is-active:not(.is-closing)');
    if (!el) { ind.style.opacity = '0'; return; }
    ind.classList.toggle('is-snap', snap);
    ind.style.opacity = '1';
    ind.style.width = `${el.offsetWidth}px`;
    ind.style.transform = `translate3d(${el.offsetLeft}px,0,0)`;
  };
  const updateOverflow = () => {
    const sc = scroller.current;
    if (!sc) return;
    const next = { over: sc.scrollWidth > sc.clientWidth + 1, left: sc.scrollLeft > 1, right: sc.scrollLeft + sc.clientWidth < sc.scrollWidth - 1 };
    setOv((o) => (o.over === next.over && o.left === next.left && o.right === next.right ? o : next));
  };

  useLayoutEffect(() => {
    measure(!measured.current);
    updateOverflow();
    const sc = scroller.current;
    const el = sc?.querySelector<HTMLElement>('.tab.is-active:not(.is-closing)');
    if (sc && el) {
      if (el.offsetLeft < sc.scrollLeft) sc.scrollTo({ left: el.offsetLeft - 8, behavior: measured.current ? 'smooth' : 'auto' });
      else if (el.offsetLeft + el.offsetWidth > sc.scrollLeft + sc.clientWidth) sc.scrollTo({ left: el.offsetLeft + el.offsetWidth - sc.clientWidth + 8, behavior: measured.current ? 'smooth' : 'auto' });
    }
    if (ws.tabs.length) { measured.current = true; setReady(true); }
  }, [ws.activeTabId, ws.tabs, ghosts.current.length]);

  const idKey = rows.map((r) => r.tab.id).join('|');
  useEffect(() => {
    const sc = scroller.current;
    if (!sc) return;
    const ro = new ResizeObserver(() => { measure(true); updateOverflow(); });
    ro.observe(sc);
    sc.querySelectorAll('.tab').forEach((t) => ro.observe(t));
    return () => ro.disconnect();
  }, [idKey]);

  const onPointerDown = (e: PointerEvent, tab: Tab, index: number) => {
    if (e.button === 1) { e.preventDefault(); return; }
    if (e.button !== 0 || (e.target as Element).closest('.tab-close,.tab-rename')) return;
    activateTabById(tab.id);
    const els = Array.from(scroller.current?.querySelectorAll<HTMLElement>('.tab:not(.is-closing)') ?? []);
    beginReorder({
      event: e, els, index, axis: 'x', gap: 2,
      onActiveChange: (a) => strip.current?.classList.toggle('is-reordering', a),
      onCommit: reorderTab,
    });
  };

  const onKeyDown = (e: KeyboardEvent, tab: Tab, index: number) => {
    const go = (i: number) => {
      const t = ws.tabs[(i + ws.tabs.length) % ws.tabs.length];
      activateTabById(t.id);
      requestAnimationFrame(() => scroller.current?.querySelector<HTMLElement>(`.tab[data-id="${t.id}"]`)?.focus());
    };
    if (e.key === 'ArrowRight') { e.preventDefault(); go(index + 1); }
    else if (e.key === 'ArrowLeft') { e.preventDefault(); go(index - 1); }
    else if (e.key === 'Home') { e.preventDefault(); go(0); }
    else if (e.key === 'End') { e.preventDefault(); go(ws.tabs.length - 1); }
    else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); activateTabById(tab.id); getController().focusActive(); }
    else if (e.key === 'Delete') { e.preventDefault(); closeTabById(tab.id); }
    else if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) { e.preventDefault(); const r = (e.currentTarget as HTMLElement).getBoundingClientRect(); openTabContextMenu(tab.id, r.left, r.bottom + 4); }
  };

  const scrollBy = (d: number) => scroller.current?.scrollBy({ left: d, behavior: 'smooth' });
  let tabIndex = -1;

  return (
    <div class={`tb-tabs${ov.over ? ' is-overflow' : ''}${ready ? ' is-ready' : ''}`} ref={strip}>
      {ov.over && (
        <button class="tab-arrow" aria-label="Scroll tabs left" disabled={!ov.left} onClick={() => scrollBy(-220)}><Icon name="chevronLeft" size={14} /></button>
      )}
      <div
        class={`tab-scroller${ov.over ? ' has-fade' : ''}${ov.left ? ' fade-l' : ''}${ov.right ? ' fade-r' : ''}`}
        ref={scroller} role="tablist" aria-label="Terminal tabs" onScroll={updateOverflow}
      >
        <div class="tab-indicator" ref={indicator} style={active?.color ? `--ind-tag:${active.color}` : undefined} />
        {rows.map(({ tab, ghost }) => {
          const idx = ghost ? -1 : ++tabIndex;
          const isActive = tab.id === ws.activeTabId;
          const { icon, color } = tabIcon(tab);
          const label = tabLabel(tab);
          const f = flags[tab.id];
          const paneCount = leaves(tab.root).length;
          return (
            <div
              key={tab.id} data-id={tab.id} id={`tab-${tab.id}`} role="tab" aria-selected={isActive} aria-controls={`panel-${tab.id}`} aria-hidden={ghost || undefined}
              tabIndex={isActive && !ghost ? 0 : -1}
              class={`tab${isActive ? ' is-active' : ''}${ghost ? ' is-closing' : ''}${tab.color ? ' has-tag' : ''}`}
              style={`--tab-icon:${color || 'var(--accent-2)'}${tab.color ? `;--tab-tag:${tab.color}` : ''}`}
              onMouseDown={(e) => { if (!(e.target as Element).closest('.tab-rename')) e.preventDefault(); }}
              onPointerDown={ghost ? undefined : (e) => onPointerDown(e, tab, idx)}
              onAuxClick={(e) => { if (e.button === 1 && !ghost) { e.preventDefault(); closeTabById(tab.id); } }}
              onDblClick={() => { if (!ghost) startRename(tab.id); }}
              onContextMenu={(e) => { e.preventDefault(); if (!ghost) openTabContextMenu(tab.id, e.clientX, e.clientY); }}
              onKeyDown={ghost ? undefined : (e) => onKeyDown(e, tab, idx)}
            >
              <Icon name={icon} size={14} class="tab-icon" />
              {renaming === tab.id && !ghost ? (
                <RenameInput
                  initial={label}
                  onDone={(v) => {
                    uiStore.set({ renamingTabId: null });
                    if (v !== null && (v.trim() !== label || tab.customTitle)) renameTabTo(tab.id, v);
                    getController().focusActive();
                  }}
                />
              ) : (
                <span class="tab-title">{label}</span>
              )}
              {!ghost && <TabGit tab={tab} />}
              {paneCount > 1 && <span class="tab-panes" aria-label={`${paneCount} panes`}>{paneCount}</span>}
              <span class="tab-end">
                {(f?.bell || f?.activity) && !isActive && (
                  <span class={`tab-flag${f.bell ? ' is-bell' : ''}`} aria-label={f.bell ? 'Bell' : 'New output'}>
                    {f.bell ? <Icon name="bell" size={12} /> : <i />}
                  </span>
                )}
                <button class="tab-close" tabIndex={-1} aria-label={`Close ${label}`} onClick={(e) => { e.stopPropagation(); closeTabById(tab.id); }}>
                  <Icon name="x" size={12} />
                </button>
              </span>
            </div>
          );
        })}
      </div>
      {ov.over && (
        <>
          <button class="tab-arrow" aria-label="Scroll tabs right" disabled={!ov.right} onClick={() => scrollBy(220)}><Icon name="chevronRight" size={14} /></button>
          <button class="tab-arrow tab-list-btn" data-tip="All tabs" aria-label="Show all tabs" onClick={(e) => openTabListMenu((e.currentTarget as HTMLElement).getBoundingClientRect())}><Icon name="list" size={14} /></button>
        </>
      )}
    </div>
  );
}

export { openColorMenu };
